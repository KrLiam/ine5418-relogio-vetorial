use std::cmp::Ordering;

use serde::{Deserialize, Serialize};
use wincode::{SchemaRead, SchemaWrite, WriteError, io::Writer};


#[derive(Debug, Clone, PartialEq, PartialOrd, Serialize, Deserialize, SchemaWrite, SchemaRead)]
#[serde(transparent)]
pub struct Counter {
    pub version: u64
}

impl Counter {
    pub fn new() -> Counter {
        Counter { version: 0 }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, SchemaWrite, SchemaRead)]
#[serde(transparent)]
pub struct VectorClock {
    pub values: Vec<Counter>,
}

impl VectorClock {
    pub fn new(n: usize) -> VectorClock {
        let mut values = Vec::with_capacity(n);
        for _ in 0..n {
            values.push(Counter::new());
        }
        Self { values }
    }

    pub fn increment(&mut self, index: usize) {
        self.values[index].version += 1;
    }

    pub fn merge(&mut self, other: &VectorClock) {
        if self.values.len() != other.values.len() {
            return;
        }
        for (i, counter) in other.values.iter().enumerate() {
            self.values[i].version = self.values[i].version.max(counter.version);
        }
    }

    pub fn common_ancestor(&self, other: &VectorClock) -> Option<VectorClock> {
        if self.values.len() != other.values.len() {
            return None;
        }
        let mut result = VectorClock::new(self.values.len());
        for (i, counter) in other.values.iter().enumerate() {
            result.values[i].version = self.values[i].version.min(counter.version);
        }
        Some(result)
    }

    pub fn json(&self) -> Option<String> {
        serde_json::to_string(self).ok()
    }

    pub fn from_json(json: &str) -> Option<Self> {
        serde_json::from_str(json).ok()
    }

    pub fn bin_into(&self, w: impl Writer) -> Result<(), WriteError> {
        wincode::serialize_into(w, self)
    }

    pub fn bin(&self) -> Option<Vec<u8>> {
        let mut w = vec![];
        self.bin_into(&mut w).ok()?;
        Some(w)
    }

    pub fn from_bin(bin: &[u8]) -> Option<VectorClock> {
        wincode::deserialize(bin).ok()
    }
}

impl PartialOrd for VectorClock {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        if self.values.len() != other.values.len() {
            return None;
        }

        let mut result = None;

        for (self_counter, other_counter) in self.values.iter().zip(other.values.iter()) {
            if self_counter > other_counter {
                match result {
                    Some(Ordering::Less) => { return None },
                    _ => { result = Some(Ordering::Greater) },
                }
            }
            else if self_counter < other_counter {
                match result {
                    Some(Ordering::Greater) => { return None },
                    _ => { result = Some(Ordering::Less) },
                }
            }
            else {
                match result {
                    None => { result = Some(Ordering::Equal) },
                    _ => {},
                }
            }
        }

        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_new() {
        let clock = VectorClock::new(3);
        assert_eq!(clock.values.len(), 3);
        assert_eq!(clock.values[0].version, 0);
        assert_eq!(clock.values[1].version, 0);
        assert_eq!(clock.values[2].version, 0);
    }

    #[test]
    fn test_eq() {
        let clock1 = VectorClock::new(3);
        let mut clock2 = VectorClock::new(3);
        assert_eq!(clock1, clock2, "equal clocks");
        clock2.values[0].version += 1;
        assert_ne!(clock1, clock2, "unequal clocks");
    }

    #[test]
    fn test_ord() {
        let mut clock1 = VectorClock::new(3);
        let mut clock2 = VectorClock::new(3);

        assert_eq!(true, clock1 <= clock2, "<= when equal");
        assert_eq!(true, clock1 >= clock2, ">= when equal");
        assert_eq!(false, clock1 < clock2, "< when equal");
        assert_eq!(false, clock1 > clock2, "> when equal");

        clock2.values[0].version += 1; // [0, 0, 0] [1, 0, 0]
        assert_eq!(true, clock1 < clock2, "< when clock2 is greater");
        assert_eq!(false, clock1 > clock2, "> when clock2 is greater");
        assert_eq!(true, clock1 <= clock2, "<= when clock2 is greater");
        assert_eq!(false, clock1 >= clock2, ">= when clock2 is greater");
        assert_eq!(false, clock2 < clock1, "< when clock2 is greater");
        assert_eq!(true, clock2 > clock1, "> when clock2 is greater");
        assert_eq!(false, clock2 <= clock1, "<= when clock2 is greater");
        assert_eq!(true, clock2 >= clock1, ">= when clock2 is greater");

        clock1.values[1].version += 1; // [0, 1, 0] [1, 0, 0]
        assert_eq!(false, clock1 < clock2, "< when not comparable");
        assert_eq!(false, clock1 > clock2, "> when not comparable");
        assert_eq!(false, clock1 <= clock2, "<= when not comparable");
        assert_eq!(false, clock1 >= clock2, ">= when not comparable");
        assert_eq!(false, clock2 < clock1, "< when not comparable");
        assert_eq!(false, clock2 > clock1, "> when not comparable");
        assert_eq!(false, clock2 <= clock1, "<= when not comparable");
        assert_eq!(false, clock2 >= clock1, ">= when not comparable");

        clock1.values[0].version += 1; // [1, 1, 0] [1, 0, 0]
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
        let clock = VectorClock::new(3);
        let json = clock.json().unwrap();
        println!("{json}");

        let clock2 = VectorClock::from_json(&json).unwrap();
        assert_eq!(clock, clock2);
    }

    #[test]
    fn serialize_bincode() {
        let mut clock = VectorClock::new(3);
        clock.increment(0);
        clock.increment(2);

        let bin = clock.bin().unwrap();
        let clock2 = VectorClock::from_bin(&bin).unwrap();
        assert_eq!(clock, clock2);
    }
}
