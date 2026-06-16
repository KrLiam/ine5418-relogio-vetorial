use std::hash::{Hash, Hasher};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::VectorClock;


pub trait Command<S> {
    /// Applies the command to the state.
    fn apply(&self, state: &mut S);

    /// Returns the command that applies the reverse operation
    /// of this command.
    fn reverse(&self) -> Self;
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct LogId {
    pub sender: Uuid,
    pub number: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogEntry<C> {
    pub id: LogId,
    pub timestamp: VectorClock,
    pub command: C,
}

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

pub trait Replicable: Sized {
    /// The command type that mutates this state.
    type Command: Command<Self>;

    /// Applies the commands onto the state.
    fn apply<'s: 'd, 'd>(&'s mut self, delta: impl Iterator<Item=&'d LogEntry<Self::Command>>) {
        for entry in delta {
            entry.command.apply(self);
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
        local_delta: &[LogEntry<Self::Command>],
        remote_delta: &[LogEntry<Self::Command>]
    ) -> Vec<LogEntry<Self::Command>>;
}


#[derive(Debug, Clone, Default)]
pub struct Counter {
    pub value: i64
}
impl Counter {
    pub fn new() -> Counter {
        Counter { value: 0 }
    }

    pub fn increment(&mut self, delta: u64) {
        self.value = self.value.saturating_add(delta as i64);
    }

    pub fn decrement(&mut self, delta: u64) {
        self.value = self.value.saturating_sub(delta as i64);
    }
}
impl Replicable for Counter {
    type Command = CounterCommand;
    
    fn resolve(
        &mut self,
        local_delta: &[LogEntry<Self::Command>],
        remote_delta: &[LogEntry<Self::Command>]
    ) -> Vec<LogEntry<Self::Command>> {
        // CounterCommand is commutative and associative.
        //
        // Simply apply the remote delta onto local state.
        for entry in remote_delta {
            entry.command.apply(self);
        }

        // The resulting log simply contains both deltas.
        let mut result = local_delta.iter()
            .cloned()
            .collect::<Vec<_>>();
        result.extend(remote_delta.iter().cloned());

        result
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum CounterCommand {
    Increment(u64),
    Decrement(u64),
}
use CounterCommand::*;


impl Command<Counter> for CounterCommand {
    fn apply(&self, state: &mut Counter) {
        match self {
            Increment(delta) => { state.increment(*delta); },
            Decrement(delta) => { state.decrement(*delta); }
        }
    }

    fn reverse(&self) -> Self {
        match self {
            Increment(delta) => { Decrement(*delta) },
            Decrement(delta) => { Increment(*delta) }
        }
    }
}


/*
pub struct Counter ...

pub struct List ...

pub struct Map ...

pub enum MapCommand<K, V, VCommand>
where VCommand: Command<V> {
    Insert {
        key: K,
        value: V,
    },
    Remove {
        key: K,
    },
    Modify {
        key: K,
        value_command: VCommand,
    },
}

// MapCommand<String, Counter, CounterCommand>
MapCommand::Insert {
    key: "Hello".to_owned(),
    value: Counter::new(),
}
MapCommand::Modify {
    key: "Hello".to_owned(),
    value_command: CounterCommand::Increment(1),
}

pub struct DataBase {
    pub state: Map<String, Counter>
}
*/