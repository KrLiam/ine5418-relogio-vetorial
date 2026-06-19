use std::{cmp::Ordering, fmt::Display, hash::{Hash, Hasher}};
use indexmap::IndexSet;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{clock::VectorClock, group::format_id};

/// A type that implements the command pattern for mutating state `S`.
pub trait Command<S> {
    /// Applies the command to the state.
    fn apply(&mut self, state: &mut S);

    /// Returns the command that applies the reverse operation
    /// of this command.
    fn reverse(&self) -> Self;
}

/// Uniquely identifies a message in the log.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct LogId {
    /// The id of the node that produced the log.
    pub sender: Uuid,
    /// The sequence number, usually extracted from the node's clock counter.
    pub number: u64,
}
impl Display for LogId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s =format!("{}#{}", format_id(self.sender), self.number);
        write!(f, "{}", s)
    }
}

/// An entry in the distributed log.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEntry<C> {
    pub id: LogId,
    pub timestamp: VectorClock,
    pub command: C,
}

// Log entries are uniquely identified by their `id` member.
impl<C> Hash for LogEntry<C> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}
impl<C> PartialEq for LogEntry<C> {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}
impl<C> Eq for LogEntry<C> {}

/// Defines the result of a tie resolution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TieResult {
    LocalFirst,
    RemoteFirst,
}

/// A type that implements command operations and
/// application/conflict resolution logic.
pub trait Replicable: Sized + Default + Clone + Serialize + for<'de> Deserialize<'de> {
    /// The type that implement the Command trait for this type.
    type Command: Command<Self> + Clone + Serialize + for<'de2> Deserialize<'de2>;

    
    /// Applies the log entries onto the state.
    fn apply_log<'s: 'd, 'd>(&'s mut self, delta: impl Iterator<Item=&'d mut LogEntry<Self::Command>>) {
        for entry in delta {
            self.apply(&mut entry.command);
        }
    }

    /// Applies multiple commands onto the state.
    fn apply_many<'s: 'd, 'd>(&'s mut self, commands: impl Iterator<Item=&'d mut Self::Command>) {
        for command in commands {
            command.apply(self);
        }
    }
    /// Applies the command onto the state.
    fn apply(&mut self, command: &mut Self::Command) {
        command.apply(self);
    }

    /// Resolves a tie between two conflicting log entries.
    /// 
    /// By default, the log entry with the lowest id wins (lowest sender id/number).
    fn resolve_tie(&self, local: &LogEntry<Self::Command>, remote: &LogEntry<Self::Command>) -> TieResult {
        match local.id.cmp(&remote.id) {
            Ordering::Greater => TieResult::RemoteFirst,
            Ordering::Less => TieResult::LocalFirst,
            Ordering::Equal => TieResult::LocalFirst,
        }
    }

    /// Resolves the conflict between local and remote state given the
    /// divergent local and remote commands.
    /// 
    /// At this moment, all commands in `local_delta` are currently applied
    /// and, in theory, none of the modifications in `remote_delta` are applied.
    /// 
    /// Returns a list of commands that replace `local_delta`.
    fn resolve(
        &mut self,
        local_delta: &mut [LogEntry<Self::Command>],
        remote_delta: &mut [LogEntry<Self::Command>]
    ) -> Vec<LogEntry<Self::Command>> {
        let mut local_remaining = local_delta.iter().peekable();
        let mut remote_remaining = remote_delta.iter().peekable();

        let mut merged = IndexSet::new();

        loop {
            let local = local_remaining.peek();
            let remote = remote_remaining.peek();

            let Some(&local) = local else {
                merged.extend(remote_remaining.cloned());
                break
            };
            let Some(&remote) = remote else {
                merged.extend(local_remaining.cloned());
                break
            };

            let order = local.timestamp.partial_cmp(&remote.timestamp);
            match order {
                // local > remote
                Some(Ordering::Greater) => {
                    merged.insert(remote.clone());
                    remote_remaining.next();
                },
                // local < remote
                Some(Ordering::Less) => {
                    merged.insert(local.clone());
                    local_remaining.next();
                },
                // local and remote are tied
                Some(Ordering::Equal) | None => match self.resolve_tie(local, remote) {
                    TieResult::LocalFirst => {
                        merged.insert(local.clone());
                        local_remaining.next();
                    },
                    TieResult::RemoteFirst => {
                        merged.insert(remote.clone());
                        remote_remaining.next();
                    },
                }
            }
        }
        let mut merged = merged.drain(..).collect::<Vec<_>>();
        
        // rollback local state
        for entry in local_delta.iter().rev() {
            entry.command.reverse().apply(self);
        }
        // apply merged delta
        for entry in merged.iter_mut() {
            entry.command.apply(self);
        }

        merged
    }

}
