//! Replicable counter type.

use serde::{Deserialize, Serialize};

use crate::state::{Command, LogEntry, Replicable};


/// A signed integer counter.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counter {
    pub value: i64
}
impl Counter {
    pub fn new(value: i64) -> Counter {
        Counter { value }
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
        local_delta: &mut [LogEntry<Self::Command>],
        remote_delta: &mut [LogEntry<Self::Command>]
    ) -> Vec<LogEntry<Self::Command>> {
        // CounterCommand is commutative and associative.
        //
        // Simply apply the remote delta onto local state.
        for entry in remote_delta.iter_mut() {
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

/// Operations that can be applied to a [Counter].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum CounterCommand {
    Increment(u64),
    Decrement(u64),
}
use CounterCommand::*;

impl Command<Counter> for CounterCommand {
    fn apply(&mut self, state: &mut Counter) {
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