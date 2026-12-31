//! What was worked out before, up to a total weight; the oldest use goes first.

use std::collections::HashMap;
use std::hash::Hash;

pub(crate) struct Cache<K, V> {
    limit: usize,
    weight: usize,
    clock: u64,
    entries: HashMap<K, (V, usize, u64)>,
}

impl<K: Hash + Eq + Clone, V: Clone> Cache<K, V> {
    pub fn new(limit: usize) -> Self {
        Self { limit, weight: 0, clock: 0, entries: HashMap::new() }
    }

    pub fn get(&mut self, key: &K) -> Option<V> {
        self.clock += 1;
        let entry = self.entries.get_mut(key)?;
        entry.2 = self.clock;
        Some(entry.0.clone())
    }

    pub fn put(&mut self, key: K, value: V, weight: usize) {
        self.clock += 1;
        self.weight += weight;
        if let Some(old) = self.entries.insert(key, (value, weight, self.clock)) {
            self.weight -= old.1;
        }
        while self.weight > self.limit && self.entries.len() > 1 {
            let oldest = self.entries.iter().min_by_key(|e| e.1.2).map(|e| e.0.clone());
            let gone = oldest.and_then(|k| self.entries.remove(&k));
            self.weight -= gone.map_or(0, |e| e.1);
        }
    }
}

#[test]
fn the_least_used_goes_first() {
    let mut c = Cache::new(3);
    for k in ["a", "b", "c"] {
        c.put(k, k, 1);
    }
    c.get(&"a");
    c.put("d", "d", 1);
    assert_eq!(["a", "b", "c", "d"].map(|k| c.get(&k).is_some()), [true, false, true, true]);
    c.put("big", "big", 137);
    assert!(c.get(&"big").is_some() && c.get(&"d").is_none());
}
