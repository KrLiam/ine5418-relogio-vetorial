//! Replicable atom type — wraps an arbitrary value with last-write-wins semantics.

use std::cmp::Ordering;

use indexmap::IndexSet;
use serde::{Deserialize, Serialize};

use crate::state::{Command, LogEntry, Replicable, TieResult};

/// Wraps an arbitrary value `T`, making it replicable via last-write-wins.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Atom<T: Default>(pub T);

impl<T: Default> Atom<T> {
    pub fn new(value: T) -> Self {
        Atom(value)
    }

    pub fn get(&self) -> &T {
        &self.0
    }
}

/// Operations that can be applied to an [Atom].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum AtomCommand<T> {
    Write(T),
}

impl<T> Command<Atom<T>> for AtomCommand<T>
where
    T: Default + Clone + Serialize + for<'de> Deserialize<'de>,
{
    fn apply(&mut self, state: &mut Atom<T>) {
        let AtomCommand::Write(val) = self;
        state.0 = val.clone();
    }

    fn reverse(&self) -> Self {
        // Atom overrides resolve(), so this is never reached in the replication protocol.
        unimplemented!("AtomCommand has no inverse; Atom::resolve() bypasses reverse()")
    }
}

impl<T> Replicable for Atom<T>
where
    T: Default + Clone + Serialize + for<'de> Deserialize<'de>,
{
    type Command = AtomCommand<T>;

    /// Merges local and remote deltas with last-write-wins semantics.
    ///
    /// Overrides the default resolve() because Write has no mathematical inverse,
    /// making rollback impossible. Instead, we compute the merged order and directly
    /// assign the final value without rollback.
    fn resolve(
        &mut self,
        local_delta: &mut [LogEntry<Self::Command>],
        remote_delta: &mut [LogEntry<Self::Command>],
    ) -> Vec<LogEntry<Self::Command>> {
        let mut local_iter = local_delta.iter().peekable();
        let mut remote_iter = remote_delta.iter().peekable();
        let mut merged: IndexSet<LogEntry<AtomCommand<T>>> = IndexSet::new();

        loop {
            let local = local_iter.peek();
            let remote = remote_iter.peek();

            let Some(&local) = local else {
                merged.extend(remote_iter.cloned());
                break;
            };
            let Some(&remote) = remote else {
                merged.extend(local_iter.cloned());
                break;
            };

            match local.timestamp.partial_cmp(&remote.timestamp) {
                Some(Ordering::Greater) => {
                    merged.insert(remote.clone());
                    remote_iter.next();
                }
                Some(Ordering::Less) => {
                    merged.insert(local.clone());
                    local_iter.next();
                }
                Some(Ordering::Equal) | None => match self.resolve_tie(local, remote) {
                    TieResult::LocalFirst => {
                        merged.insert(local.clone());
                        local_iter.next();
                    }
                    TieResult::RemoteFirst => {
                        merged.insert(remote.clone());
                        remote_iter.next();
                    }
                },
            }
        }

        let merged = merged.drain(..).collect::<Vec<_>>();

        // Last-write-wins: directly assign the final value (no rollback needed).
        if let Some(last) = merged.last() {
            let AtomCommand::Write(val) = &last.command;
            self.0 = val.clone();
        }

        merged
    }
}
