//! Buffered tracing layer for TUI applications
//!
//! Buffers log events during TUI operation, then flushes them all to stderr
//! when the TUI exits. This creates the illusion that logs printed continuously
//! beneath the TUI overlay.
//!
//! # Architecture
//!
//! ```text
//!                    ┌─────────────┐
//!     log events ───>│ BufferedLayer │───> LogBuffer (in-memory)
//!                    └─────────────┘           │
//!                           │                  │ on Drop
//!                           v                  v
//!                      journald           flush to stderr
//! ```
//!
//! # Usage
//!
//! ```rust,ignore
//! use vtr::logging::TuiLoggingGuard;
//!
//! // In TUI main()
//! let _guard = vtr::logging::init_tui(config, &args)?;
//!
//! // ... run TUI ...
//!
//! // When guard drops, buffered logs flush to stderr
//! ```

use std::fmt;
use std::sync::{Arc, Mutex};
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Record};
use tracing::{Event, Id, Level, Subscriber};
use tracing_subscriber::layer::Context;
use tracing_subscriber::Layer;

/// A buffered log entry
#[derive(Clone)]
struct BufferedEvent {
    timestamp: std::time::Instant,
    level: Level,
    target: String,
    message: String,
}

impl fmt::Display for BufferedEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let elapsed = self.timestamp.elapsed();
        let level_str = match self.level {
            Level::ERROR => "\x1b[31mERROR\x1b[0m",
            Level::WARN => "\x1b[33mWARN\x1b[0m",
            Level::INFO => "\x1b[32mINFO\x1b[0m",
            Level::DEBUG => "\x1b[34mDEBUG\x1b[0m",
            Level::TRACE => "\x1b[35mTRACE\x1b[0m",
        };
        write!(
            f,
            "{:>5} {:>12.3?} {} {}",
            level_str, elapsed, self.target, self.message
        )
    }
}

/// Visitor to extract the message from a tracing event
struct MessageVisitor {
    message: String,
}

impl MessageVisitor {
    fn new() -> Self {
        Self {
            message: String::new(),
        }
    }
}

impl Visit for MessageVisitor {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        if field.name() == "message" {
            self.message = format!("{:?}", value);
        } else if self.message.is_empty() {
            self.message
                .push_str(&format!("{}={:?}", field.name(), value));
        } else {
            self.message
                .push_str(&format!(" {}={:?}", field.name(), value));
        }
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "message" {
            self.message = value.to_string();
        } else {
            if !self.message.is_empty() {
                self.message.push(' ');
            }
            self.message
                .push_str(&format!("{}={}", field.name(), value));
        }
    }
}

/// Shared buffer for log events
///
/// Used with `BufferedLayer` to capture logs during TUI operation,
/// then flush them all at once when the TUI exits.
#[derive(Clone, Default)]
pub struct LogBuffer {
    inner: Arc<Mutex<LogBufferInner>>,
}

#[derive(Default)]
struct LogBufferInner {
    events: Vec<BufferedEvent>,
}

impl LogBuffer {
    /// Create a new log buffer
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(LogBufferInner {
                events: Vec::with_capacity(1000),
            })),
        }
    }

    /// Flush all buffered logs to stderr
    pub fn flush(&self) {
        let events = {
            let mut inner = self.inner.lock().unwrap();
            std::mem::take(&mut inner.events)
        };

        if events.is_empty() {
            return;
        }

        eprintln!(
            "\n\x1b[2m─── Buffered Logs ({} events) ───\x1b[0m\n",
            events.len()
        );
        for event in events {
            eprintln!("{}", event);
        }
        eprintln!();
    }

    /// Get the number of buffered events
    pub fn len(&self) -> usize {
        self.inner.lock().unwrap().events.len()
    }

    /// Check if buffer is empty
    pub fn is_empty(&self) -> bool {
        self.inner.lock().unwrap().events.is_empty()
    }

    fn push(&self, event: BufferedEvent) {
        let mut inner = self.inner.lock().unwrap();
        // Cap buffer size to prevent unbounded growth
        if inner.events.len() < 10000 {
            inner.events.push(event);
        }
    }
}

/// Tracing layer that buffers events instead of printing them
///
/// Use this with `LogBuffer` for TUI applications where logs should
/// be held until the TUI exits.
pub struct BufferedLayer {
    buffer: LogBuffer,
}

impl BufferedLayer {
    /// Create a new buffered layer
    pub fn new(buffer: LogBuffer) -> Self {
        Self { buffer }
    }

    /// Get a reference to the underlying buffer
    pub fn buffer(&self) -> &LogBuffer {
        &self.buffer
    }
}

impl<S: Subscriber> Layer<S> for BufferedLayer {
    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        let metadata = event.metadata();

        let mut visitor = MessageVisitor::new();
        event.record(&mut visitor);

        let buffered = BufferedEvent {
            timestamp: std::time::Instant::now(),
            level: *metadata.level(),
            target: metadata.target().to_string(),
            message: visitor.message,
        };

        self.buffer.push(buffered);
    }

    fn on_new_span(&self, _attrs: &Attributes<'_>, _id: &Id, _ctx: Context<'_, S>) {}
    fn on_record(&self, _span: &Id, _values: &Record<'_>, _ctx: Context<'_, S>) {}
    fn on_enter(&self, _id: &Id, _ctx: Context<'_, S>) {}
    fn on_exit(&self, _id: &Id, _ctx: Context<'_, S>) {}
    fn on_close(&self, _id: Id, _ctx: Context<'_, S>) {}
}

/// RAII guard that flushes logs on drop
///
/// When running a TUI, create this guard at startup. When the TUI exits and
/// the guard drops, all buffered logs flush to stderr - creating the illusion
/// that logs printed continuously beneath the TUI.
///
/// # Example
///
/// ```rust,ignore
/// use vtr::logging::TuiLoggingGuard;
///
/// fn run_tui() -> Result<()> {
///     let _guard = vtr::logging::init_tui(config, &args)?;
///
///     // Run TUI - logs are buffered
///     ratatui::run(app)?;
///
///     // When _guard drops here, all logs flush to stderr
///     Ok(())
/// }
/// ```
pub struct TuiLoggingGuard {
    buffer: LogBuffer,
}

impl TuiLoggingGuard {
    /// Create a new guard with the given buffer
    pub fn new(buffer: LogBuffer) -> Self {
        Self { buffer }
    }

    /// Get a reference to the buffer for manual flushing
    pub fn buffer(&self) -> &LogBuffer {
        &self.buffer
    }

    /// Manually flush buffered logs without consuming the guard
    pub fn flush(&self) {
        self.buffer.flush();
    }
}

impl Drop for TuiLoggingGuard {
    fn drop(&mut self) {
        self.buffer.flush();
    }
}
