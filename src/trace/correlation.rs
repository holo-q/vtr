//! Trace correlation for tracking logical operations across async boundaries
//!
//! Correlation IDs allow tracing a single logical operation (like a user request
//! or test scenario) across multiple async tasks, threads, or even process boundaries.
//!
//! # Design Philosophy
//!
//! In parallel systems, a single operation may spawn multiple concurrent tasks.
//! Without correlation, their interleaved traces become impossible to follow.
//! Correlation IDs thread through this chaos:
//!
//! ```text
//! [tr-a1b2] → connect
//! [tr-x9y8] → connect          <- different operation, same code path
//! [tr-a1b2]   → authenticate   <- same operation, continues
//! [tr-x9y8]   → authenticate
//! [tr-a1b2]   ← authenticate ok
//! [tr-a1b2] ← connect ok
//! [tr-x9y8]   ← authenticate err
//! [tr-x9y8] ← connect err
//! ```
//!
//! # Usage
//!
//! ```rust,ignore
//! use vtr::{with_trace_id, generate_trace_id, current_trace_id};
//!
//! // Generate a new correlation ID for this operation
//! let trace_id = generate_trace_id();
//!
//! // Execute code within the correlation context
//! with_trace_id(&trace_id, || {
//!     // All tracing events here will carry trace_id in their span
//!     connect()?;
//!     authenticate()?;
//!     operate()
//! });
//!
//! // Query current correlation ID (if any)
//! if let Some(id) = current_trace_id() {
//!     println!("Currently in trace: {}", id);
//! }
//! ```
//!
//! # Integration with VtrLayer
//!
//! The VtrLayer extracts correlation IDs from span extensions and includes them
//! in TraceSnapshot records, enabling filtering and reconstruction of operation
//! traces from the ring buffer.

use std::sync::atomic::{AtomicU64, Ordering};
use tracing::Span;

/// Counter for generating unique trace IDs within this process
static TRACE_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Correlation ID stored in span extensions
///
/// This wrapper type allows storing the trace_id in span extensions
/// for retrieval during event processing.
#[derive(Clone, Debug)]
pub struct CorrelationId(pub String);

/// Generate a new unique trace correlation ID
///
/// Format: `tr-{counter:08x}` (e.g., "tr-00000001", "tr-0000002a")
///
/// The counter is process-local and monotonically increasing.
/// For cross-process correlation, consider using UUIDs or including
/// process/host identifiers.
///
/// # Example
///
/// ```rust
/// use vtr::generate_trace_id;
///
/// let id1 = generate_trace_id();
/// let id2 = generate_trace_id();
/// assert_ne!(id1, id2);
/// assert!(id1.starts_with("tr-"));
/// ```
pub fn generate_trace_id() -> String {
    let counter = TRACE_COUNTER.fetch_add(1, Ordering::Relaxed);
    format!("tr-{:08x}", counter)
}

/// Execute code within a trace correlation context
///
/// Creates a new span with the given trace_id and executes the closure
/// within it. All tracing events emitted during execution will inherit
/// this correlation context.
///
/// # Arguments
///
/// * `id` - The correlation ID to attach to this execution context
/// * `f` - The closure to execute within the correlation context
///
/// # Returns
///
/// The return value of the closure
///
/// # Example
///
/// ```rust
/// use vtr::{with_trace_id, generate_trace_id};
///
/// let trace_id = generate_trace_id();
///
/// let result = with_trace_id(&trace_id, || {
///     // Traces here are correlated
///     42
/// });
///
/// assert_eq!(result, 42);
/// ```
pub fn with_trace_id<F, R>(id: &str, f: F) -> R
where
    F: FnOnce() -> R,
{
    // Create a span with trace_id as a field for display
    let span = tracing::info_span!("correlated", trace_id = %id);

    // Store the correlation ID in span extensions for programmatic access
    span.with_subscriber(|(id_ref, dispatch)| {
        if let Some(registry) = dispatch.downcast_ref::<tracing_subscriber::Registry>() {
            use tracing_subscriber::registry::LookupSpan;
            if let Some(span_ref) = registry.span(id_ref) {
                span_ref
                    .extensions_mut()
                    .insert(CorrelationId(id.to_string()));
            }
        }
    });

    let _guard = span.enter();
    f()
}

/// Query the current correlation ID from the active span, if any
///
/// Walks up the span ancestry looking for a CorrelationId in extensions.
/// Returns None if no correlation context is active.
///
/// # Example
///
/// ```rust,ignore
/// use vtr::{with_trace_id, current_trace_id};
///
/// // Outside correlation context
/// assert!(current_trace_id().is_none());
///
/// with_trace_id("tr-test", || {
///     // Inside correlation context
///     assert_eq!(current_trace_id(), Some("tr-test".to_string()));
/// });
/// ```
pub fn current_trace_id() -> Option<String> {
    // Get the current span and check extensions
    let span = Span::current();
    span.with_subscriber(|(id, dispatch)| {
        // Try to downcast to Registry for extension access
        if let Some(registry) = dispatch.downcast_ref::<tracing_subscriber::Registry>() {
            use tracing_subscriber::registry::LookupSpan;

            // Walk up the span ancestry looking for a correlation ID
            let mut current = registry.span(id);
            while let Some(span_ref) = current {
                if let Some(correlation) = span_ref.extensions().get::<CorrelationId>() {
                    return Some(correlation.0.clone());
                }
                current = span_ref.parent();
            }
        }
        None
    })
    .flatten()
}

/// Extract correlation ID from a span's extensions
///
/// This is used by VtrLayer to include correlation IDs in TraceSnapshot.
/// Returns None if no correlation ID is set on this span or its ancestors.
pub fn extract_trace_id<S>(span: &tracing_subscriber::registry::SpanRef<'_, S>) -> Option<String>
where
    S: for<'a> tracing_subscriber::registry::LookupSpan<'a>,
{
    // Check this span first
    if let Some(correlation) = span.extensions().get::<CorrelationId>() {
        return Some(correlation.0.clone());
    }

    // Walk up ancestry
    let mut current = span.parent();
    while let Some(parent) = current {
        if let Some(correlation) = parent.extensions().get::<CorrelationId>() {
            return Some(correlation.0.clone());
        }
        current = parent.parent();
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generate_trace_id_unique() {
        let id1 = generate_trace_id();
        let id2 = generate_trace_id();
        let id3 = generate_trace_id();

        assert_ne!(id1, id2);
        assert_ne!(id2, id3);
        assert_ne!(id1, id3);
    }

    #[test]
    fn generate_trace_id_format() {
        let id = generate_trace_id();
        assert!(id.starts_with("tr-"));
        assert_eq!(id.len(), 11); // "tr-" + 8 hex chars
    }

    #[test]
    fn with_trace_id_returns_value() {
        let result = with_trace_id("tr-test", || 42);
        assert_eq!(result, 42);
    }

    #[test]
    fn with_trace_id_nested() {
        let outer = generate_trace_id();
        let inner = generate_trace_id();

        with_trace_id(&outer, || {
            // Outer context
            with_trace_id(&inner, || {
                // Inner context - should see inner ID
            });
            // Back to outer context
        });
    }

    #[test]
    fn correlation_id_clone() {
        let id = CorrelationId("tr-test".to_string());
        let cloned = id.clone();
        assert_eq!(id.0, cloned.0);
    }
}
