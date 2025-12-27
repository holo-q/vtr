//! VTR tracing layer - captures events to ring buffer
//!
//! VtrLayer is a tracing Layer that captures all events to a ring buffer
//! for adaptive verbosity. On test failure, the buffer can be materialized
//! to provide full execution context.
//!
//! # Event Capture
//!
//! The layer captures all tracing events with:
//! - Semantic kind (vtr_kind field or default to Event)
//! - All additional fields as key-value pairs
//! - Source location (file:line)
//! - Call depth for tree visualization

use std::sync::{Arc, Mutex};
use tracing::span;
use tracing::Subscriber;
use tracing_subscriber::layer::{Context, Layer};
use tracing_subscriber::registry::LookupSpan;

use super::buffer::RingBuffer;
use super::correlation::CorrelationId;
use super::kind::TraceKind;

/// Snapshot of a trace event for the ring buffer
#[derive(Debug, Clone)]
pub struct TraceSnapshot {
    /// Call depth when event occurred
    pub depth: u32,
    /// Semantic category (extracted from vtr_kind field or Event)
    pub kind: TraceKind,
    /// Target module path
    pub target: String,
    /// Event name
    pub name: String,
    /// Formatted message
    pub message: String,
    /// Additional fields captured from the event (excludes message and vtr_kind)
    pub fields: Vec<(String, String)>,
    /// Source file (if available)
    pub file: Option<String>,
    /// Source line (if available)
    pub line: Option<u32>,
    /// Correlation ID for tracking logical operations across async boundaries
    ///
    /// Set via `with_trace_id()` in the correlation module. Enables filtering
    /// and reconstruction of operation traces from the ring buffer. When parallel
    /// operations interleave their traces, the correlation ID threads through
    /// the chaos to identify which events belong to which logical operation.
    pub trace_id: Option<String>,
}

impl TraceSnapshot {
    /// Format a single trace line for display
    ///
    /// Renders the snapshot as a depth-prefixed line with semantic markers:
    /// ```text
    /// │ │ ● checkpoint: initialization complete @ src/main.rs:42
    /// ```
    ///
    /// # Arguments
    /// * `color` - Whether to include ANSI color codes
    pub fn format_line(&self, color: bool) -> String {
        let mut out = String::new();

        // Depth prefix: vertical bars for nesting visualization
        // Uses dim color to avoid distraction from the actual content
        for _ in 0..self.depth {
            if color {
                out.push_str("\x1b[2m│ \x1b[0m"); // dim vertical bar
            } else {
                out.push_str("| ");
            }
        }

        // Kind marker with semantic color
        let marker = self.kind.marker();
        if !marker.is_empty() {
            if color {
                out.push_str(self.ansi_color());
            }
            out.push_str(marker);
            if color {
                out.push_str("\x1b[0m");
            }
            out.push(' ');
        }

        // Message
        out.push_str(&self.message);

        // Additional fields (key=value pairs)
        if !self.fields.is_empty() {
            out.push(' ');
            for (i, (key, value)) in self.fields.iter().enumerate() {
                if i > 0 {
                    out.push(' ');
                }
                if color {
                    // cyan for field names, green for values
                    out.push_str(&format!("\x1b[36m{}\x1b[0m=\x1b[32m{}\x1b[0m", key, value));
                } else {
                    out.push_str(&format!("{}={}", key, value));
                }
            }
        }

        // Location (file:line) in dim
        if let (Some(file), Some(line)) = (&self.file, self.line) {
            if color {
                out.push_str(&format!(" \x1b[2m@ {}:{}\x1b[0m", file, line));
            } else {
                out.push_str(&format!(" @ {}:{}", file, line));
            }
        }

        out
    }

    /// Get ANSI color code for this trace kind
    fn ansi_color(&self) -> &'static str {
        match self.kind.color() {
            "cyan" => "\x1b[36m",
            "white" => "\x1b[37m",
            "magenta" => "\x1b[35m",
            "yellow" => "\x1b[33m",
            "blue" => "\x1b[34m",
            "red" => "\x1b[31m",
            "green" => "\x1b[32m",
            "red_bold" => "\x1b[1;31m",
            _ => "",
        }
    }
}

/// VTR tracing layer - tracks depth and captures events to ring buffer
pub struct VtrLayer {
    buffer: Arc<Mutex<RingBuffer<TraceSnapshot>>>,
}

impl VtrLayer {
    /// Create a new VTR layer with given buffer capacity
    pub fn new(capacity: usize) -> Self {
        Self {
            buffer: Arc::new(Mutex::new(RingBuffer::new(capacity))),
        }
    }

    /// Create with default capacity (10K events)
    pub fn default_capacity() -> Self {
        Self::new(10_000)
    }

    /// Get a handle to the buffer for draining on error
    pub fn buffer(&self) -> Arc<Mutex<RingBuffer<TraceSnapshot>>> {
        Arc::clone(&self.buffer)
    }

    /// Drain the buffer (typically called on test failure)
    pub fn drain(&self) -> Vec<TraceSnapshot> {
        self.buffer.lock().unwrap().drain()
    }
}

impl<S> Layer<S> for VtrLayer
where
    S: Subscriber + for<'a> LookupSpan<'a>,
{
    fn on_new_span(&self, _attrs: &span::Attributes<'_>, _id: &span::Id, _ctx: Context<'_, S>) {
        // Could store span metadata in extensions here
    }

    fn on_enter(&self, _id: &span::Id, _ctx: Context<'_, S>) {
        // Depth tracking handled via DepthGuard in semantic macros
    }

    fn on_exit(&self, _id: &span::Id, _ctx: Context<'_, S>) {
        // Depth tracking handled via DepthGuard in semantic macros
    }

    fn on_event(&self, event: &tracing::Event<'_>, ctx: Context<'_, S>) {
        // Use span ancestry for depth (async-safe) instead of thread-local storage.
        // Thread-local breaks when tokio tasks migrate between threads.
        let depth = ctx.event_scope(event).map_or(0, |scope| scope.count()) as u32;
        let metadata = event.metadata();

        // Use full EventVisitor to capture message, kind, and all fields
        let mut visitor = EventVisitor::default();
        event.record(&mut visitor);

        // Use extracted kind or fall back to Event
        let kind = visitor.kind.unwrap_or(TraceKind::Event);

        // Extract correlation ID from span extensions (walks up ancestry)
        // This enables filtering ring buffer events by logical operation
        let trace_id = ctx.event_scope(event).and_then(|scope| {
            for span in scope {
                if let Some(correlation) = span.extensions().get::<CorrelationId>() {
                    return Some(correlation.0.clone());
                }
            }
            None
        });

        let snapshot = TraceSnapshot {
            depth,
            kind,
            target: metadata.target().to_string(),
            name: metadata.name().to_string(),
            message: visitor.message,
            fields: visitor.fields,
            file: metadata.file().map(|s| s.to_string()),
            line: metadata.line(),
            trace_id,
        };

        if let Ok(mut buffer) = self.buffer.lock() {
            buffer.push(snapshot);
        }
    }
}

/// Full event visitor that captures message, vtr_kind, and all other fields
///
/// This visitor extracts:
/// - `message`: The primary event message
/// - `vtr_kind`: Semantic trace category (maps to TraceKind)
/// - All other fields as key-value pairs for context
#[derive(Default)]
struct EventVisitor {
    /// The event message
    message: String,
    /// Semantic trace kind (from vtr_kind field)
    kind: Option<TraceKind>,
    /// Additional fields (excludes message and vtr_kind)
    fields: Vec<(String, String)>,
}

impl tracing::field::Visit for EventVisitor {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        let name = field.name();
        let val = format!("{:?}", value);
        if name == "message" {
            // Strip surrounding quotes from debug format
            self.message = val.trim_matches('"').to_string();
        } else if name != "vtr_kind" {
            // Capture all other fields (except vtr_kind which is handled in record_str)
            self.fields.push((name.to_string(), val));
        }
    }

    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        let name = field.name();
        if name == "message" {
            self.message = value.to_string();
        } else if name == "vtr_kind" {
            // Map vtr_kind string to TraceKind enum
            self.kind = Some(match value {
                "state" => TraceKind::State,
                "decision" => TraceKind::Decision,
                "boundary" => TraceKind::Boundary,
                "effect" => TraceKind::Effect,
                "checkpoint" => TraceKind::Checkpoint,
                "error" => TraceKind::Error,
                "enter" => TraceKind::Enter,
                "exit" => TraceKind::Exit,
                _ => TraceKind::Event,
            });
        } else {
            self.fields.push((name.to_string(), value.to_string()));
        }
    }

    fn record_i64(&mut self, field: &tracing::field::Field, value: i64) {
        let name = field.name();
        if name != "vtr_kind" && name != "message" {
            self.fields.push((name.to_string(), value.to_string()));
        }
    }

    fn record_u64(&mut self, field: &tracing::field::Field, value: u64) {
        let name = field.name();
        if name != "vtr_kind" && name != "message" {
            self.fields.push((name.to_string(), value.to_string()));
        }
    }

    fn record_bool(&mut self, field: &tracing::field::Field, value: bool) {
        let name = field.name();
        if name != "vtr_kind" && name != "message" {
            self.fields.push((name.to_string(), value.to_string()));
        }
    }

    fn record_f64(&mut self, field: &tracing::field::Field, value: f64) {
        let name = field.name();
        if name != "vtr_kind" && name != "message" {
            self.fields.push((name.to_string(), value.to_string()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layer_creation() {
        let layer = VtrLayer::new(100);
        assert!(layer.buffer.lock().unwrap().is_empty());
    }

    #[test]
    fn default_capacity() {
        let layer = VtrLayer::default_capacity();
        assert_eq!(layer.buffer.lock().unwrap().capacity(), 10_000);
    }

    #[test]
    fn format_line_basic() {
        let snapshot = TraceSnapshot {
            depth: 0,
            kind: TraceKind::Checkpoint,
            target: "test".to_string(),
            name: "event".to_string(),
            message: "initialization complete".to_string(),
            fields: vec![],
            file: Some("main.rs".to_string()),
            line: Some(42),
            trace_id: None,
        };

        let line = snapshot.format_line(false);
        assert!(line.contains("●")); // checkpoint marker
        assert!(line.contains("initialization complete"));
        assert!(line.contains("@ main.rs:42"));
    }

    #[test]
    fn format_line_with_depth() {
        let snapshot = TraceSnapshot {
            depth: 2,
            kind: TraceKind::State,
            target: "test".to_string(),
            name: "event".to_string(),
            message: "connected".to_string(),
            fields: vec![],
            file: None,
            line: None,
            trace_id: None,
        };

        let line = snapshot.format_line(false);
        // Should have 2 depth prefixes
        assert!(line.starts_with("| | "));
        assert!(line.contains("◆")); // state marker
    }

    #[test]
    fn format_line_with_fields() {
        let snapshot = TraceSnapshot {
            depth: 0,
            kind: TraceKind::Event,
            target: "test".to_string(),
            name: "event".to_string(),
            message: "processing".to_string(),
            fields: vec![
                ("count".to_string(), "42".to_string()),
                ("status".to_string(), "ok".to_string()),
            ],
            file: None,
            line: None,
            trace_id: None,
        };

        let line = snapshot.format_line(false);
        assert!(line.contains("processing"));
        assert!(line.contains("count=42"));
        assert!(line.contains("status=ok"));
    }

    #[test]
    fn format_line_colored() {
        let snapshot = TraceSnapshot {
            depth: 1,
            kind: TraceKind::Error,
            target: "test".to_string(),
            name: "event".to_string(),
            message: "connection failed".to_string(),
            fields: vec![("reason".to_string(), "timeout".to_string())],
            file: Some("net.rs".to_string()),
            line: Some(100),
            trace_id: None,
        };

        let line = snapshot.format_line(true);
        // Should contain ANSI codes
        assert!(line.contains("\x1b["));
        assert!(line.contains("✗")); // error marker
        assert!(line.contains("connection failed"));
    }

    #[test]
    fn all_trace_kinds_have_markers() {
        // Verify each kind produces expected markers
        let kinds = [
            (TraceKind::Enter, "→"),
            (TraceKind::Exit, "←"),
            (TraceKind::State, "◆"),
            (TraceKind::Decision, "?"),
            (TraceKind::Effect, "!"),
            (TraceKind::Checkpoint, "●"),
            (TraceKind::Error, "✗"),
        ];

        for (kind, expected_marker) in kinds {
            let snapshot = TraceSnapshot {
                depth: 0,
                kind,
                target: "test".to_string(),
                name: "event".to_string(),
                message: "test".to_string(),
                fields: vec![],
                file: None,
                line: None,
                trace_id: None,
            };
            let line = snapshot.format_line(false);
            assert!(
                line.contains(expected_marker),
                "Kind {:?} should produce marker '{}', got: {}",
                kind,
                expected_marker,
                line
            );
        }
    }

    #[test]
    fn snapshot_with_trace_id() {
        // Verify trace_id is correctly stored for correlation filtering
        let snapshot = TraceSnapshot {
            depth: 0,
            kind: TraceKind::Event,
            target: "test".to_string(),
            name: "event".to_string(),
            message: "correlated event".to_string(),
            fields: vec![],
            file: None,
            line: None,
            trace_id: Some("tr-00000001".to_string()),
        };

        // trace_id is used for filtering/querying the ring buffer, not for display
        assert_eq!(snapshot.trace_id, Some("tr-00000001".to_string()));
        let line = snapshot.format_line(false);
        assert!(line.contains("correlated event"));
    }
}
