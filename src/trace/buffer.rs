//! Ring buffer for adaptive verbosity
//!
//! VTR uses a ring buffer to trace everything at full verbosity into memory.
//! Zero disk I/O during normal operation. On failure, the buffer materializes
//! to provide full context leading up to the error.
//!
//! ## Block-Wide Collapse
//!
//! The `drain_collapsed()` method applies pattern detection to fold repeated
//! span-aligned blocks, dramatically reducing output for stable-state loops.
//!
//! ```text
//! // Instead of 90 lines of repeated poll cycles:
//! → poll needs=0
//! ← poll
//! → poll needs=0
//! ← poll
//! ... (×28 more)
//!
//! // drain_collapsed() produces:
//! → poll needs=0
//! ← poll
//! [×29 more]
//! ```

use std::collections::VecDeque;

use super::layer::TraceSnapshot;
use super::patterns::{collapse_recursive, CollapsedOutput};

/// Fixed-capacity ring buffer that discards oldest items when full
///
/// Used for adaptive verbosity: trace everything to buffer,
/// only materialize on failure.
#[derive(Debug, Clone)]
pub struct RingBuffer<T> {
    buffer: VecDeque<T>,
    capacity: usize,
}

impl<T> RingBuffer<T> {
    /// Create a new ring buffer with given capacity
    pub fn new(capacity: usize) -> Self {
        assert!(capacity > 0, "Ring buffer capacity must be > 0");
        Self {
            buffer: VecDeque::with_capacity(capacity),
            capacity,
        }
    }

    /// Push an item, dropping oldest if at capacity
    pub fn push(&mut self, item: T) {
        if self.buffer.len() >= self.capacity {
            self.buffer.pop_front();
        }
        self.buffer.push_back(item);
    }

    /// Drain all items from the buffer
    pub fn drain(&mut self) -> Vec<T> {
        self.buffer.drain(..).collect()
    }

    /// Get current count of items
    pub fn len(&self) -> usize {
        self.buffer.len()
    }

    /// Check if empty
    pub fn is_empty(&self) -> bool {
        self.buffer.is_empty()
    }

    /// Peek at items without removing
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.buffer.iter()
    }

    /// Clear all items
    pub fn clear(&mut self) {
        self.buffer.clear();
    }

    /// Get the capacity
    pub fn capacity(&self) -> usize {
        self.capacity
    }
}

impl<T> Default for RingBuffer<T> {
    fn default() -> Self {
        Self::new(10_000)
    }
}

// ═══════════════════════════════════════════════════════════════════════════════
// TraceSnapshot-specific methods
// ═══════════════════════════════════════════════════════════════════════════════

impl RingBuffer<TraceSnapshot> {
    /// Drain all items with block-wide collapse applied
    ///
    /// Unlike `drain()` which returns raw events, this method applies
    /// pattern detection to fold repeated span-aligned blocks.
    ///
    /// # Algorithm
    ///
    /// 1. Parse events into span tree (→ content ←)
    /// 2. Recursively collapse inner spans first
    /// 3. Group consecutive same-structure spans by hash
    /// 4. Emit first occurrence + collapse indicator for repetitions
    ///
    /// # Example
    ///
    /// ```rust,ignore
    /// let events = buffer.drain_collapsed();
    /// for event in events {
    ///     println!("{}", event.format_colored(0));
    /// }
    /// ```
    pub fn drain_collapsed(&mut self) -> Vec<CollapsedOutput> {
        let events = self.drain();
        collapse_recursive(&events)
    }

    /// Peek at collapsed view without draining
    ///
    /// Useful for inspecting the buffer without consuming it.
    pub fn peek_collapsed(&self) -> Vec<CollapsedOutput> {
        let events: Vec<_> = self.iter().cloned().collect();
        collapse_recursive(&events)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_buffer_basic() {
        let mut buffer = RingBuffer::new(3);
        buffer.push(1);
        buffer.push(2);
        buffer.push(3);
        assert_eq!(buffer.len(), 3);
    }

    #[test]
    fn ring_buffer_overflow() {
        let mut buffer = RingBuffer::new(3);
        buffer.push(1);
        buffer.push(2);
        buffer.push(3);
        buffer.push(4);
        let items: Vec<_> = buffer.iter().copied().collect();
        assert_eq!(items, vec![2, 3, 4]);
    }

    #[test]
    fn drain_clears_buffer() {
        let mut buffer = RingBuffer::new(10);
        buffer.push("a");
        buffer.push("b");
        let items = buffer.drain();
        assert_eq!(items, vec!["a", "b"]);
        assert!(buffer.is_empty());
    }
}
