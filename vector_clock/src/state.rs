use std::hash::{Hash, Hasher};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::clock::VectorClock;

/// A type that implements the command pattern for mutating state `S`.
pub trait Command<S> {
    /// Applies the command to the state.
    fn apply(&mut self, state: &mut S);

    /// Returns the command that applies the reverse operation
    /// of this command.
    fn reverse(&self) -> Self;
}

/// Uniquely identifies a message in the log.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LogId {
    /// The id of the node that produced the log.
    pub sender: Uuid,
    /// The sequence number, usually extracted from the node's clock counter.
    pub number: u64,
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


/// A type that implements command operations and
/// application/conflict resolution logic.
pub trait Replicable: Sized + Default + Clone {
    /// The type that implement the Command trait for this type.
    type Command: Command<Self>;

    
    /// Applies the log entries onto the state.
    fn apply_log<'s: 'd, 'd>(&'s mut self, delta: impl Iterator<Item=&'d mut LogEntry<Self::Command>>) {
        for entry in delta {
            self.apply(&mut entry.command);
        }
    }

    /// Applies the command onto the state.
    fn apply<'s: 'd, 'd>(&'s mut self, command: &mut Self::Command) {
        command.apply(self);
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
    ) -> Vec<LogEntry<Self::Command>>;
}
