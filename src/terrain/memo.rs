//! A small thread-safe memo table for pure functions.
//!
//! Worldgen workers share one generator, so caches must be `Sync`. Values are
//! computed outside the lock (a computation may itself consult the table) and
//! a full shard is simply cleared: entries are pure functions of their keys,
//! so losing one costs time, never changes an answer.

use std::collections::HashMap;
use std::hash::{BuildHasher, Hash, RandomState};
use std::sync::Mutex;

const SHARDS: usize = 16;

pub struct Memo<K, V> {
    shards: Box<[Mutex<HashMap<K, V>>]>,
    per_shard: usize,
    hasher: RandomState,
}

impl<K: Hash + Eq + Copy, V: Clone> Memo<K, V> {
    /// A table holding at most about `capacity` entries.
    pub fn new(capacity: usize) -> Self {
        Self {
            shards: (0..SHARDS).map(|_| Mutex::new(HashMap::new())).collect(),
            per_shard: (capacity / SHARDS).max(16),
            hasher: RandomState::new(),
        }
    }

    fn shard(&self, key: &K) -> &Mutex<HashMap<K, V>> {
        &self.shards[(self.hasher.hash_one(key) as usize) % SHARDS]
    }

    pub fn get(&self, key: K) -> Option<V> {
        self.shard(&key).lock().unwrap_or_else(|e| e.into_inner()).get(&key).cloned()
    }

    pub fn insert(&self, key: K, value: V) {
        let mut map = self.shard(&key).lock().unwrap_or_else(|e| e.into_inner());
        if map.len() >= self.per_shard {
            map.clear();
        }
        map.insert(key, value);
    }

    pub fn get_or_compute(&self, key: K, compute: impl FnOnce() -> V) -> V {
        if let Some(v) = self.get(key) {
            return v;
        }
        let v = compute();
        self.insert(key, v.clone());
        v
    }
}
