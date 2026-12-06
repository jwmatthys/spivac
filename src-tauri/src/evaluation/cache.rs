use super::{ComputedView, EvaluationError};
use serde_json::Value;
use std::collections::VecDeque;
use std::mem::size_of;
use std::sync::{Arc, Mutex};

const DEFAULT_BUDGET: usize = 64 * 1024 * 1024;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CacheStats {
    pub hits: u64,
    pub misses: u64,
    pub evictions: u64,
    pub entries: usize,
    pub estimated_bytes: usize,
}

struct Entry {
    key: Vec<u8>,
    view: Arc<ComputedView>,
    bytes: usize,
}

struct Inner {
    entries: VecDeque<Entry>,
    budget: usize,
    stats: CacheStats,
}

/// Shared, disposable LRU of completed results. The budget estimates owned
/// cache memory; callers can keep returned views alive after eviction.
#[derive(Clone)]
pub struct EvaluationCache(Arc<Mutex<Inner>>);

impl Default for EvaluationCache {
    fn default() -> Self {
        Self::new(DEFAULT_BUDGET)
    }
}

impl EvaluationCache {
    pub fn new(estimated_byte_budget: usize) -> Self {
        Self(Arc::new(Mutex::new(Inner {
            entries: VecDeque::new(),
            budget: estimated_byte_budget,
            stats: CacheStats::default(),
        })))
    }

    pub fn clear(&self) -> Result<(), EvaluationError> {
        let mut inner = self.0.lock().map_err(|_| EvaluationError::CachePoisoned)?;
        inner.entries.clear();
        inner.stats.entries = 0;
        inner.stats.estimated_bytes = 0;
        Ok(())
    }

    pub fn stats(&self) -> Result<CacheStats, EvaluationError> {
        Ok(self
            .0
            .lock()
            .map_err(|_| EvaluationError::CachePoisoned)?
            .stats)
    }

    pub(super) fn get(&self, key: &[u8]) -> Result<Option<Arc<ComputedView>>, EvaluationError> {
        let mut inner = self.0.lock().map_err(|_| EvaluationError::CachePoisoned)?;
        if let Some(position) = inner.entries.iter().position(|entry| entry.key == key) {
            let entry = inner
                .entries
                .remove(position)
                .ok_or_else(|| EvaluationError::Invalid("cache entry disappeared".into()))?;
            let result = Arc::clone(&entry.view);
            inner.entries.push_back(entry);
            inner.stats.hits += 1;
            Ok(Some(result))
        } else {
            inner.stats.misses += 1;
            Ok(None)
        }
    }

    pub(super) fn insert(
        &self,
        key: Vec<u8>,
        view: Arc<ComputedView>,
    ) -> Result<(), EvaluationError> {
        let bytes = estimate(key.capacity(), &view);
        let mut inner = self.0.lock().map_err(|_| EvaluationError::CachePoisoned)?;
        if bytes > inner.budget {
            return Ok(());
        }
        if let Some(position) = inner.entries.iter().position(|entry| entry.key == key) {
            if let Some(old) = inner.entries.remove(position) {
                inner.stats.estimated_bytes -= old.bytes;
            }
        }
        while inner.stats.estimated_bytes > inner.budget - bytes {
            if let Some(old) = inner.entries.pop_front() {
                inner.stats.estimated_bytes -= old.bytes;
                inner.stats.evictions += 1;
            } else {
                break;
            }
        }
        inner.stats.estimated_bytes += bytes;
        inner.entries.push_back(Entry { key, view, bytes });
        inner.stats.entries = inner.entries.len();
        Ok(())
    }
}

fn value_bytes(value: &Value) -> usize {
    match value {
        Value::String(s) => s.capacity(),
        Value::Array(values) => {
            values.capacity() * size_of::<Value>() + values.iter().map(value_bytes).sum::<usize>()
        }
        Value::Object(values) => values
            .iter()
            .map(|(key, value)| 64 + key.capacity() + size_of::<Value>() + value_bytes(value))
            .sum(),
        _ => 0,
    }
}

fn estimate(key_capacity: usize, view: &ComputedView) -> usize {
    let mut bytes = size_of::<Entry>()
        + key_capacity
        + size_of::<ComputedView>()
        + view.frames.capacity() * size_of::<super::ComputedFrame>();
    for frame in &view.frames {
        bytes = bytes.saturating_add(
            frame.observations.capacity() * size_of::<super::ComputedObservation>(),
        );
        for item in &frame.observations {
            bytes = bytes
                .saturating_add(item.analysis_id.as_str().len())
                .saturating_add(item.observation.id.as_str().len())
                .saturating_add(
                    item.observation
                        .track_id
                        .as_ref()
                        .map_or(0, |id| id.as_str().len()),
                );
            for (key, value) in &item.observation.extensions {
                bytes = bytes
                    .saturating_add(64 + key.capacity() + size_of::<Value>() + value_bytes(value));
            }
        }
    }
    bytes
}
