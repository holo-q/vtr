//! Execution tracing - the T in VTR
//!
//! Tracers capture the runtime behavior of verification runs.
//! Traces are structured events (category, name, timestamp, data) that
//! telegraph state transitions and diagnostic information.

use std::time::Instant;
use std::sync::{Arc, Mutex};

/// A single trace event
///
/// Represents one moment in the execution timeline. Events are cheap to emit
/// and collected for post-analysis and prompt generation.
#[derive(Debug, Clone)]
pub struct TraceEvent {
    /// When this event occurred
    pub timestamp: Instant,

    /// Category (e.g., "window", "x11", "test", "spawn")
    pub category: &'static str,

    /// Event name (e.g., "mapped", "focus_gained", "assertion_failed")
    pub name: &'static str,

    /// Structured data as JSON string
    /// Keep this lightweight - just the essential context
    pub data: String,
}

impl TraceEvent {
    /// Create a new trace event
    pub fn new(category: &'static str, name: &'static str, data: impl Into<String>) -> Self {
        Self {
            timestamp: Instant::now(),
            category,
            name,
            data: data.into(),
        }
    }

    /// Create a trace event with current timestamp
    pub fn at(category: &'static str, name: &'static str, data: impl Into<String>) -> Self {
        Self::new(category, name, data)
    }

    /// Elapsed time since this event
    pub fn elapsed(&self) -> std::time::Duration {
        self.timestamp.elapsed()
    }
}

/// Trait for tracers
///
/// Tracers are thread-safe collectors of execution events.
/// Implementations can be in-memory, journald, file-based, etc.
pub trait Tracer: Send + Sync {
    /// Emit a trace event
    fn emit(&self, event: TraceEvent);

    /// Retrieve all collected events
    fn events(&self) -> Vec<TraceEvent>;

    /// Clear all events
    fn clear(&self);
}

/// Simple in-memory trace collector
///
/// This is the default tracer implementation. Events are stored in a Vec
/// behind a Mutex. Cloning is cheap (Arc).
#[derive(Clone)]
pub struct TraceCollector {
    events: Arc<Mutex<Vec<TraceEvent>>>,
}

impl TraceCollector {
    /// Create a new trace collector
    pub fn new() -> Self {
        Self {
            events: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Get a snapshot of all events
    pub fn snapshot(&self) -> Vec<TraceEvent> {
        self.events.lock().unwrap().clone()
    }

    /// Count of collected events
    pub fn len(&self) -> usize {
        self.events.lock().unwrap().len()
    }

    /// Check if empty
    pub fn is_empty(&self) -> bool {
        self.events.lock().unwrap().is_empty()
    }

    /// Filter events by category
    pub fn by_category(&self, category: &str) -> Vec<TraceEvent> {
        self.events
            .lock()
            .unwrap()
            .iter()
            .filter(|e| e.category == category)
            .cloned()
            .collect()
    }
}

impl Tracer for TraceCollector {
    fn emit(&self, event: TraceEvent) {
        self.events.lock().unwrap().push(event);
    }

    fn events(&self) -> Vec<TraceEvent> {
        self.snapshot()
    }

    fn clear(&self) {
        self.events.lock().unwrap().clear();
    }
}

impl Default for TraceCollector {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trace_collector_basic() {
        let tracer = TraceCollector::new();
        tracer.emit(TraceEvent::new("test", "start", "{}"));
        tracer.emit(TraceEvent::new("test", "end", "{}"));

        assert_eq!(tracer.len(), 2);
        let events = tracer.events();
        assert_eq!(events[0].name, "start");
        assert_eq!(events[1].name, "end");
    }

    #[test]
    fn trace_collector_filter() {
        let tracer = TraceCollector::new();
        tracer.emit(TraceEvent::new("window", "mapped", "{}"));
        tracer.emit(TraceEvent::new("x11", "event", "{}"));
        tracer.emit(TraceEvent::new("window", "focused", "{}"));

        let window_events = tracer.by_category("window");
        assert_eq!(window_events.len(), 2);
    }

    #[test]
    fn trace_collector_clear() {
        let tracer = TraceCollector::new();
        tracer.emit(TraceEvent::new("test", "event", "{}"));
        assert_eq!(tracer.len(), 1);

        tracer.clear();
        assert!(tracer.is_empty());
    }
}
