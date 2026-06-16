use std::{hash::Hash, collections::HashMap, ops::Deref};

use serde::{Deserialize, Serialize};

use crate::state::{Command, LogEntry, Replicable};


#[derive(Debug, Clone)]
pub struct Map<K, V> {
    value: HashMap<K, V>
}
impl<K, V> Map<K, V> {
    pub fn new() -> Self {
        Self { value: HashMap::new() }
    }
}

impl<K, V> Default for Map<K, V> {
    fn default() -> Self {
        Map::new()
    }
}

// allow for accessing immutable HashMap methods for Map
impl<K, V> Deref for Map<K, V> {
    type Target = HashMap<K, V>;

    fn deref(&self) -> &Self::Target {
        &self.value
    }
}
// impl<K, V> DerefMut for Map<K, V> {
//     fn deref_mut(&mut self) -> &mut Self::Target {
//         &mut self.value
//     }
// }

impl<K, V> Replicable for Map<K, V>
where
    V: Replicable + Clone,
    K: PartialEq + Eq + Hash + Clone
{
    type Command = MapCommand<K, V>;

    fn resolve(
        &mut self,
        _local_delta: &[LogEntry<Self::Command>],
        _remote_delta: &[LogEntry<Self::Command>]
    ) -> Vec<crate::state::LogEntry<Self::Command>> {
        todo!()
    }
}


#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum MapCommand<K, V: Replicable> {
    Insert(K, V),
    Remove(K),
    Modify(K, V::Command),
    // commands used internally
    InsertReversible { key: K, value: V, prev_value: Option<V> },
    RemoveReversible { key: K, prev_value: Option<V> },
}

impl<K, V> Command<Map<K, V>> for MapCommand<K, V>
where
    V: Replicable + Clone,
    K: PartialEq + Eq + Hash + Clone
{
    fn apply(&self, state: &mut Map<K, V>) {
        match self {
            MapCommand::Insert(key, value) => {
                state.value.insert(key.clone(), value.clone());
            },
            MapCommand::Remove(key) => {
                state.value.remove(key);
            },
            MapCommand::Modify(key, command) => {
                if let Some(value) = state.value.get_mut(key) {
                    command.apply(value);
                }
            },
            MapCommand::InsertReversible { key, value , ..} => {
                state.value.insert(key.clone(), value.clone());
            },
            MapCommand::RemoveReversible { key, .. } => {
                state.value.remove(key);
            },

        }
    }

    fn reverse(&self) -> Self {
        match self {
            MapCommand::Insert(_, _) => {
                panic!("Cannot reverse MapCommand::Insert. Should use MapCommand::InsertReversible instead.")
            },
            MapCommand::Remove(_) => {
                panic!("Cannot reverse MapCommand::Remove. Should use MapCommand::RemoveReversible instead.")
            },
            MapCommand::Modify(key, command) => {
                MapCommand::Modify(key.clone(), command.reverse())
            },
            MapCommand::InsertReversible { key, value, prev_value } => {
                match prev_value {
                    Some(prev_value) => {
                        MapCommand::InsertReversible {
                            key: key.clone(),
                            value: prev_value.clone(),
                            prev_value: Some(value.clone()),
                        }                    },
                    None => {
                        MapCommand::RemoveReversible {
                            key: key.clone(),
                            prev_value: Some(value.clone()),
                        }
                    }
                }
            },
            MapCommand::RemoveReversible { key, prev_value } => {
                match prev_value {
                    Some(prev_value) => {
                        MapCommand::InsertReversible {
                            key: key.clone(),
                            value: prev_value.clone(),
                            prev_value: None,
                        }
                    }
                    None => {
                        // a remove command with no previous value does nothing
                        // so reversing a no-op command should return a no-op command
                        MapCommand::RemoveReversible {
                            key: key.clone(),
                            prev_value: None,
                        }
                    }
                }
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::types::{Counter, CounterCommand};

use super::*;

    #[test]
    fn commands() {
        let mut map = Map::<i32, Counter>::new();

        map.apply_command(&MapCommand::Insert(0, Counter::new()));
        map.apply_command(&MapCommand::Insert(1, Counter::new()));
        map.apply_command(&MapCommand::Insert(2, Counter::new()));
        
        map.apply_command(&MapCommand::Modify(0, CounterCommand::Increment(5)));
        map.apply_command(&MapCommand::Modify(0, CounterCommand::Decrement(1)));
        map.apply_command(&MapCommand::Modify(1, CounterCommand::Increment(3)));

        map.apply_command(&MapCommand::Remove(2));

        assert_eq!(map.len(), 2);
        assert_eq!(map.get(&0).unwrap().value, 4);
        assert_eq!(map.get(&1).unwrap().value, 3);

        println!("{:?}", *map);
    }
}