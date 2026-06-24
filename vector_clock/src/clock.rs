use std::{cmp::Ordering, collections::HashMap, fmt::Display};

use serde::{Deserialize, Serialize};
use uuid::Uuid;
use wincode::{SchemaRead, SchemaWrite};


#[derive(Debug, Clone, Default, PartialEq, PartialOrd, Serialize, Deserialize, SchemaWrite, SchemaRead)]
#[serde(transparent)]
struct Counter {
    pub version: u64
}

impl Counter {
    pub fn new() -> Counter {
        Counter { version: 0 }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct VectorClock {
    values: HashMap<Uuid, Counter>,
}

impl VectorClock {
    pub fn new(ids: impl Iterator<Item=Uuid>) -> VectorClock {
        let mut values = HashMap::new();
        for id in ids {
            values.insert(id, Counter::new());
        }
        Self { values }
    }

    pub fn get(&self, id: &Uuid) -> u64 {
        self.values.get(id).map(|c| c.version).unwrap_or(0)
    }

    pub fn ids(&self) -> impl Iterator<Item = Uuid> + '_ {
        self.values.keys().copied()
    }

    pub fn set(&mut self, id: Uuid, version: u64) {
        let counter = self.values.entry(id).or_default();
        counter.version = version;
    }

    pub fn increment(&mut self, id: Uuid) {
        let counter = self.values.entry(id).or_default();
        counter.version += 1;
    }

    pub fn merge(&mut self, other: &VectorClock) {
        for (id, counter) in other.values.iter() {
            let entry = self.values.entry(*id)
                .or_insert(Counter::new());
            entry.version = entry.version.max(counter.version);
        }
    }

    pub fn common_ancestor(&self, other: &VectorClock) -> Option<VectorClock> {
        let mut result = VectorClock::new(std::iter::empty());
        for (id, self_counter) in &self.values {
            if let Some(other_counter) = other.values.get(id) {
                let min_v = self_counter.version.min(other_counter.version);
                if min_v > 0 {
                    result.values.insert(*id, Counter { version: min_v });
                }
            }
        }
        Some(result)
    }

    pub fn json(&self) -> Option<String> {
        serde_json::to_string(self).ok()
    }

    pub fn from_json(json: &str) -> Option<Self> {
        serde_json::from_str(json).ok()
    }

    // pub fn bin_into(&self, w: impl Writer) -> Result<(), WriteError> {
    //     wincode::serialize_into(w, self)
    // }

    // pub fn bin(&self) -> Option<Vec<u8>> {
    //     let mut w = vec![];
    //     self.bin_into(&mut w).ok()?;
    //     Some(w)
    // }

    //pub fn from_bin(bin: &[u8]) -> Option<VectorClock> {
    //    wincode::deserialize(bin).ok()
    //}
}

impl PartialOrd for VectorClock {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        let mut greater = false;
        let mut less = false;

        let all_keys = self.values.keys()
            .chain(other.values.keys());

        for id in all_keys {
            let self_v = self.values.get(id).map_or(0, |c| c.version);
            let other_v = other.values.get(id).map_or(0, |c| c.version);

            if self_v > other_v {
                greater = true;
            }
            else if self_v < other_v {
                less = true;
            }
        }

        match (greater, less) {
            (true, false) => Some(Ordering::Greater),
            (false, true) => Some(Ordering::Less),
            (false, false) => Some(Ordering::Equal),
            (true, true) => None,
        }
    }
}


impl Display for VectorClock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut v = self.values.iter().collect::<Vec<_>>();
        v.sort_by_key(|(id, _)| **id);

        let v = v.iter().map(|(_, c)| c.version).collect::<Vec<_>>();
        let s = serde_json::to_string(&v).unwrap();
        write!(f, "{}", s)
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    fn id1() -> Uuid { Uuid::from_u128(1) }
    fn id2() -> Uuid { Uuid::from_u128(2) }
    fn id3() -> Uuid { Uuid::from_u128(3) }

    #[test]
    fn test_new() {
        let clock = VectorClock::new(vec![id1(), id2(), id3()].into_iter());
        assert_eq!(clock.values.len(), 3);
        assert_eq!(clock.values.get(&id1()).unwrap().version, 0);
        assert_eq!(clock.values.get(&id2()).unwrap().version, 0);
        assert_eq!(clock.values.get(&id3()).unwrap().version, 0);
    }

    #[test]
    fn test_eq() {
        let clock1 = VectorClock::new(vec![id1(), id2(), id3()].into_iter());
        let mut clock2 = VectorClock::new(vec![id1(), id2(), id3()].into_iter());
        assert_eq!(clock1, clock2, "equal clocks");
        clock2.increment(id1());
        assert_ne!(clock1, clock2, "unequal clocks");
    }

    #[test]
    fn test_ord() {
        let mut clock1 = VectorClock::new(vec![id1(), id2(), id3()].into_iter());
        let mut clock2 = VectorClock::new(vec![id1(), id2(), id3()].into_iter());

        assert_eq!(true, clock1 <= clock2, "<= when equal");
        assert_eq!(true, clock1 >= clock2, ">= when equal");
        assert_eq!(false, clock1 < clock2, "< when equal");
        assert_eq!(false, clock1 > clock2, "> when equal");

        clock2.increment(id1()); // clock1: [0,0,0], clock2: [1,0,0]
        assert_eq!(true, clock1 < clock2, "< when clock2 is greater");
        assert_eq!(false, clock1 > clock2, "> when clock2 is greater");
        assert_eq!(true, clock1 <= clock2, "<= when clock2 is greater");
        assert_eq!(false, clock1 >= clock2, ">= when clock2 is greater");
        assert_eq!(false, clock2 < clock1, "< when clock2 is greater");
        assert_eq!(true, clock2 > clock1, "> when clock2 is greater");
        assert_eq!(false, clock2 <= clock1, "<= when clock2 is greater");
        assert_eq!(true, clock2 >= clock1, ">= when clock2 is greater");

        clock1.increment(id2()); // clock1: [0,1,0], clock2: [1,0,0]
        assert_eq!(false, clock1 < clock2, "< when not comparable");
        assert_eq!(false, clock1 > clock2, "> when not comparable");
        assert_eq!(false, clock1 <= clock2, "<= when not comparable");
        assert_eq!(false, clock1 >= clock2, ">= when not comparable");
        assert_eq!(false, clock2 < clock1, "< when not comparable");
        assert_eq!(false, clock2 > clock1, "> when not comparable");
        assert_eq!(false, clock2 <= clock1, "<= when not comparable");
        assert_eq!(false, clock2 >= clock1, ">= when not comparable");

        clock1.increment(id1()); // clock1: [1,1,0], clock2: [1,0,0]
        assert_eq!(false, clock1 < clock2, "< when clock1 is greater");
        assert_eq!(true, clock1 > clock2, "> when clock1 is greater");
        assert_eq!(false, clock1 <= clock2, "<= when clock1 is greater");
        assert_eq!(true, clock1 >= clock2, ">= when clock1 is greater");
        assert_eq!(true, clock2 < clock1, "< when clock1 is greater");
        assert_eq!(false, clock2 > clock1, "> when clock1 is greater");
        assert_eq!(true, clock2 <= clock1, "<= when clock1 is greater");
        assert_eq!(false, clock2 >= clock1, ">= when clock1 is greater");
    }
    
    #[test]
    fn serialize_json() {
        let clock = VectorClock::new(vec![id1(), id2(), id3()].into_iter());
        let json = clock.json().unwrap();
        println!("{json}");

        let clock2 = VectorClock::from_json(&json).unwrap();
        assert_eq!(clock, clock2);
    }

    // #[test]
    // fn serialize_bincode() {
    //     let mut clock = VectorClock::new(vec![id1(), id2(), id3()].into_iter());
    //     clock.increment(&id1());
    //     clock.increment(&id3());

    //     let bin = clock.bin().unwrap();
    //     let clock2 = VectorClock::from_bin(&bin).unwrap();
    //     assert_eq!(clock, clock2);
    // }
}
