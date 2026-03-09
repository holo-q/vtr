//! VTR Tracing - First-class execution tracing
//!
//! Traces are situated logs with depth markers, semantic categories,
//! and full location context. Every decision point traces.
//!
//! # Design Philosophy
//!
//! VTR treats traces as first-class citizens, not afterthoughts. Each trace event
//! carries semantic meaning (Enter, State, Decision, etc.), depth context for
//! call stack visualization, and full location information.
//!
//! The trace system is designed for:
//! - Zero-allocation hot paths (ring buffer)
//! - Structured semantic categories (not just "info" vs "debug")
//! - Visual markers that telegraph program flow
//! - Integration with tracing ecosystem via custom Layer

mod kind;
mod depth;
mod macros;
mod format;
mod layer;
mod buffer;
mod correlation;
mod compacting;
mod patterns;

// Journald logging infrastructure (moved from spaceship-std)
mod journald;
mod journald_compacting;
mod buffered;

pub use kind::TraceKind;
pub use depth::{current_depth, DepthGuard};
pub use macros::{boundary, checkpoint, decision, effect, scope, state, trace_error};
pub use format::VtrFormat;
pub use layer::{VtrLayer, TraceSnapshot};
pub use buffer::RingBuffer;
pub use correlation::{
    with_trace_id, generate_trace_id, current_trace_id, extract_trace_id, CorrelationId,
};
pub use compacting::CompactingStderrLayer;
pub use patterns::{collapse_recursive, CollapsedOutput, SpanBlock, FieldDelta};

// Journald layers for systemd logging
pub use journald::JournaldLayer;
pub use journald_compacting::CompactingJournaldLayer;

// TUI buffering for log deferral
pub use buffered::{BufferedLayer, LogBuffer, TuiLoggingGuard};

use std::sync::{Arc, Mutex};
use tracing_subscriber::prelude::*;
use tracing_subscriber::fmt;
use tracing_subscriber::EnvFilter;

/// Initialize VTR tracing with default configuration
///
/// Sets up tracing with:
/// - Stderr output with VtrFormat (semantic markers + depth visualization)
/// - VtrLayer capturing to ring buffer (10,000 events default)
/// - EnvFilter (respects RUST_LOG environment variable)
///
/// Returns a handle to the ring buffer for inspection/dump on failure.
///
/// # Example
///
/// ```rust,no_run
/// let buffer = vtr::trace::init();
/// tracing::info!("VTR tracing initialized");
/// // On failure, dump buffer contents:
/// // let events = buffer.lock().unwrap().drain();
/// ```
///
/// # Integration with spaceship-std
///
/// For production use, prefer `spaceship_std::init_logging!()` which provides:
/// - journald sink for systemd service logs
/// - Structured field extraction
/// - VTR semantic marker support
///
/// This init function is primarily for standalone testing and development.
pub fn init() -> Arc<Mutex<RingBuffer<TraceSnapshot>>> {
    init_with_capacity(10_000)
}

/// Initialize VTR tracing with custom ring buffer capacity
///
/// # Arguments
///
/// * `capacity` - Maximum number of events to retain in ring buffer
///
/// # Returns
///
/// Handle to the ring buffer for inspection. On test failure, call
/// `buffer.lock().unwrap().drain()` to get all captured events.
///
/// # Example
///
/// ```rust,ignore
/// // Large capacity for complex integration tests
/// let buffer = vtr::trace::init_with_capacity(50_000);
///
/// // Run tests...
///
/// // On failure, dump the trace
/// if test_failed {
///     let events = buffer.lock().unwrap().drain();
///     for event in events {
///         eprintln!("{:?}", event);
///     }
/// }
/// ```
///
/// # Ring Buffer Strategy
///
/// The ring buffer enables "adaptive verbosity": trace everything at full
/// detail into memory, but only materialize on failure. Zero disk I/O during
/// normal operation, full context on errors.
pub fn init_with_capacity(capacity: usize) -> Arc<Mutex<RingBuffer<TraceSnapshot>>> {
    // Create VtrLayer which captures events to ring buffer
    let vtr_layer = VtrLayer::new(capacity);
    let buffer = vtr_layer.buffer();

    // Stderr output with VtrFormat for semantic markers and depth visualization
    let fmt_layer = fmt::layer()
        .with_writer(std::io::stderr)
        .event_format(VtrFormat::new());

    let filter = EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| EnvFilter::new("info"));

    tracing_subscriber::registry()
        .with(filter)
        .with(vtr_layer)
        .with(fmt_layer)
        .init();

    buffer
}
