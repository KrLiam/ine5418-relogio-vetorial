
pub trait Command<S> {
    /// Applies the command to the state.
    fn apply(&self, state: &mut S);

    /// Returns the command that applies the reverse operation
    /// of this command.
    fn reverse(&self) -> Self;
}

pub trait HasCommand: Sized {
    type CommandType: Command<Self>;
}


#[derive(Debug, Clone)]
pub struct Counter {
    pub value: u64
}
impl Counter {
    pub fn new() -> Counter {
        Counter { value: 0 }
    }

    pub fn increment(&mut self, delta: u64) {
        self.value = self.value.saturating_add(delta);
    }

    pub fn decrement(&mut self, delta: u64) {
        self.value = self.value.saturating_sub(delta);
    }
}
impl HasCommand for Counter {
    type CommandType = CounterCommand;
}

#[derive(Debug, Clone)]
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

pub fn f<V: HasCommand>() {
    let a = <Counter as HasCommand>::CommandType::Increment(1);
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