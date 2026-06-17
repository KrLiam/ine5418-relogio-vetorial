use std::{cmp::Ordering, collections::HashMap, hash::Hash, ops::Deref};

use serde::{Deserialize, Serialize};

use crate::state::{Command, LogEntry, Replicable, TieResult};


#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Map<K: Hash + Eq, V> {
    value: HashMap<K, V>
}
impl<K: Hash + Eq, V> Map<K, V> {
    pub fn new() -> Self {
        Self { value: HashMap::new() }
    }
}

impl<K: Hash + Eq, V> Default for Map<K, V> {
    fn default() -> Self {
        Map::new()
    }
}

// allow for accessing immutable HashMap methods for Map
impl<K: Hash + Eq, V> Deref for Map<K, V> {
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
    K: PartialEq + Eq + Hash + Clone + Serialize + for<'de> Deserialize<'de>,
    V: Replicable,
    V::Command: Clone,
{
    type Command = MapCommand<K, V>;

    fn resolve(
        &mut self,
        local_delta: &mut [LogEntry<Self::Command>],
        remote_delta: &mut [LogEntry<Self::Command>]
    ) -> Vec<LogEntry<Self::Command>> {
        let mut local_remaining = local_delta.iter().peekable();
        let mut remote_remaining = remote_delta.iter().peekable();

        let mut merged = vec![];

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
                    merged.push(remote.clone());
                    remote_remaining.next();
                },
                // local < remote
                Some(Ordering::Less) => {
                    merged.push(local.clone());
                    local_remaining.next();
                },
                // local and remote are tied
                Some(Ordering::Equal) | None => match self.resolve_tie(local, remote) {
                    TieResult::LocalFirst => {
                        merged.push(local.clone());
                        local_remaining.next();
                    },
                    TieResult::RemoteFirst => {
                        merged.push(remote.clone());
                        remote_remaining.next();
                    },
                }
            }
        }
        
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


#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(bound(serialize = "K: Serialize", deserialize = "K: Deserialize<'de>"))]
pub enum MapCommand<K, V>
where
    V: Replicable,
{
    Insert(K, V),
    Remove(K),
    Modify(K, V::Command),
    // commands used internally
    InsertReversible { key: K, value: V, prev_value: Option<V> },
    RemoveReversible { key: K, prev_value: Option<V> },
}

impl<K, V> MapCommand<K, V>
where
    K: PartialEq + Eq + Hash + Clone,
    V: Replicable,
{
    /// Retains the current value of the target key so operations
    /// like insertion/removal can be safely reversed.
    pub fn retain_state(&mut self, state: &Map<K, V>) {
        match self {
            MapCommand::Insert(key, value) |
            MapCommand::InsertReversible { key, value, .. } => {
                *self = MapCommand::InsertReversible {
                    key: key.clone(),
                    value: value.clone(),
                    prev_value: state.get(key).cloned(),
                };
            },
            MapCommand::Remove(key) |
            MapCommand::RemoveReversible { key, .. }=> {
                *self = MapCommand::RemoveReversible {
                    key: key.clone(),
                    prev_value: state.get(&key).cloned()
                };
            },
            _ => {}
        }
    }
}

impl<K, V> Command<Map<K, V>> for MapCommand<K, V>
where
    K: PartialEq + Eq + Hash + Clone,
    V: Replicable,
{
    fn apply(&mut self, state: &mut Map<K, V>) {
        self.retain_state(state);

        match self {
            MapCommand::Insert(key, value) |
            MapCommand::InsertReversible { key, value , ..} => {
                state.value.insert(key.clone(), value.clone());
            },
            MapCommand::Remove(key) |
            MapCommand::RemoveReversible { key, .. } => {
                state.value.remove(key);
            },
            MapCommand::Modify(key, command) => {
                if let Some(value) = state.value.get_mut(key) {
                    command.apply(value);
                }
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
    use crate::state::LogId;
    use crate::clock::VectorClock;
    use uuid::Uuid;

    #[test]
    fn commands() {
        let mut map = Map::<i32, Counter>::new();

        map.apply(&mut MapCommand::Insert(0, Counter::new(0)));
        map.apply(&mut MapCommand::Insert(1, Counter::new(0)));
        map.apply(&mut MapCommand::Insert(2, Counter::new(0)));
        
        map.apply(&mut MapCommand::Modify(0, CounterCommand::Increment(5)));
        map.apply(&mut MapCommand::Modify(0, CounterCommand::Decrement(1)));
        map.apply(&mut MapCommand::Modify(1, CounterCommand::Increment(3)));

        map.apply(&mut MapCommand::Remove(2));

        assert_eq!(map.len(), 2);
        assert_eq!(map.get(&0).unwrap().value, 4);
        assert_eq!(map.get(&1).unwrap().value, 3);

        println!("{:?}", *map);
    }

    #[test]
    fn retain_state() {
        let mut map = Map::<i32, Counter>::new();

        let mut cmds = vec![
            MapCommand::Insert(0, Counter::new(0)),
            MapCommand::Modify(0, CounterCommand::Increment(5)),
            MapCommand::Remove(0),
        ];

        map.apply_many(cmds.iter_mut());

        for cmd in cmds.iter() {
            assert!(matches!(cmd,
                MapCommand::InsertReversible{..} |
                MapCommand::RemoveReversible{..} |
                MapCommand::Modify(_, _)
            ));
        }
    }

    #[test]
    fn reversing() {
        let mut map = Map::<i32, Counter>::new();

        let mut cmds = vec![
            MapCommand::Insert(0, Counter::new(1)),
            MapCommand::Modify(0, CounterCommand::Increment(5)),
            MapCommand::Insert(0, Counter::new(7)),
            MapCommand::Remove(0),
        ];

        map.apply_many(cmds.iter_mut());

        assert_eq!(map.get(&0), None); 

        cmds[3].reverse().apply(&mut map);
        assert_eq!(map.get(&0).unwrap().value, 7); 

        cmds[2].reverse().apply(&mut map);
        assert_eq!(map.get(&0).unwrap().value, 6); 

        cmds[1].reverse().apply(&mut map);
        assert_eq!(map.get(&0).unwrap().value, 1);

        cmds[0].reverse().apply(&mut map);
        assert_eq!(map.get(&0), None); 
    }

    struct TestNode {
        id: Uuid,
        map: Map<i32, Counter>,
        clock: VectorClock,
        log: Vec<LogEntry<MapCommand<i32, Counter>>>,
    }

    impl TestNode {
        fn new(id: u128, all_ids: &[Uuid]) -> Self {
            Self {
                id: Uuid::from_u128(id),
                map: Map::new(),
                clock: VectorClock::new(all_ids.iter().cloned()),
                log: Vec::new(),
            }
        }

        fn apply(&mut self, mut command: MapCommand<i32, Counter>) {
            self.clock.increment(self.id);
            self.map.apply(&mut command);
            self.log.push(LogEntry {
                id: LogId { sender: self.id, number: self.clock.get(&self.id) },
                timestamp: self.clock.clone(),
                command,
            });
        }

        fn receive(&mut self, other: &TestNode) {
            let local_delta: Vec<_> = self.log.iter()
                .filter(|e| !other.log.contains(e))
                .cloned()
                .collect();
            let mut remote_delta: Vec<_> = other.log.iter()
                .filter(|e| !self.log.contains(e))
                .cloned()
                .collect();
            
            if remote_delta.is_empty() { return; }

            let i = self.log.iter()
                .position(|e| local_delta.contains(e))
                .unwrap_or(self.log.len());
            let mut actual_local_delta = self.log[i..].to_vec();

            let merged = self.map.resolve(&mut actual_local_delta, &mut remote_delta);
            
            self.clock.merge(&other.clock);
            self.clock.increment(self.id);

            self.log.truncate(i);
            for mut entry in merged {
                entry.timestamp = self.clock.clone();
                self.log.push(entry);
            }
        }
    }
    #[test]
    fn conflict_resolution_with_different_keys() {
        let id1 = Uuid::from_u128(1);
        let mut map1 = Map::<i32, Counter>::new();

        let mut map2 = Map::<i32, Counter>::new();
        let id2 = Uuid::from_u128(2);

        let mut clock1 = VectorClock::new(vec![id1, id2].into_iter());
        let mut clock2 = VectorClock::new(vec![id1, id2].into_iter());

        clock1.increment(id1);
        let mut entry1 = LogEntry {
            id: LogId { sender: id1, number: 1 },
            timestamp: clock1.clone(),
            command: MapCommand::Insert(0, Counter::new(10)),
        };

        clock2.increment(id2);
        let mut entry2 = LogEntry {
            id: LogId { sender: id2, number: 1 },
            timestamp: clock2.clone(),
            command: MapCommand::Insert(1, Counter::new(20)),
        };

        // Apply locally
        map1.apply(&mut entry1.command);
        map2.apply(&mut entry2.command);

        // Resolve conflict (merge)
        let mut local_delta = vec![entry1];
        let mut remote_delta = vec![entry2];

        let log1 = map1.resolve(&mut local_delta, &mut remote_delta);
        let log2 = map2.resolve(&mut remote_delta, &mut local_delta);

        assert_eq!(log1, log2);
        assert_eq!(map1.get(&0).unwrap().value, 10);
        assert_eq!(map1.get(&1).unwrap().value, 20);
        assert_eq!(map1.len(), 2);
        assert_eq!(map2.get(&0).unwrap().value, 10);
        assert_eq!(map2.get(&1).unwrap().value, 20);
        assert_eq!(map2.len(), 2);
    }

    #[test]
    fn conflict_resolution_3_nodes() {
        let id1 = Uuid::from_u128(1);
        let id2 = Uuid::from_u128(2);
        let id3 = Uuid::from_u128(3);
        let all_ids = vec![id1, id2, id3];

        let mut node1 = TestNode::new(1, &all_ids);
        let mut node2 = TestNode::new(2, &all_ids);
        let mut node3 = TestNode::new(3, &all_ids);

        // 1 inserts key 0 with counter value 10
        node1.apply(MapCommand::Insert(0, Counter::new(10)));

        // 2 receives the command above from 1
        node2.receive(&node1);

        // 2 modifies key 0 with increment 5
        node2.apply(MapCommand::Modify(0, CounterCommand::Increment(5)));

        // 3 receives the command from 2
        node3.receive(&node2);

        // 3 receives the command from 1
        node3.receive(&node1);

        assert_eq!(node3.map.get(&0).unwrap().value, 15);
        assert!(node3.log[0].id.sender == id1);
        assert!(node3.log[1].id.sender == id2);
    }
}
