//! VTR trace formatter - renders traces with depth markers and semantic highlighting
//!
//! Output format:
//! ```text
//! 10:30:00.123 → XSession::connect display=":99"
//! 10:30:00.124 │  ◆ Disconnected → Connecting
//! 10:30:00.125 │  │→ open_socket
//! 10:30:00.126 │  │← open_socket ok
//! ```
//!
//! # Integration with tracing-subscriber
//!
//! VtrFormat implements FormatEvent from tracing-subscriber, allowing it to
//! be used as a custom formatter in the subscriber pipeline:
//!
//! ```rust,no_run
//! use tracing_subscriber::fmt;
//! use vtr::trace::VtrFormat;
//!
//! tracing_subscriber::fmt()
//!     .event_format(VtrFormat::new())
//!     .init();
//! ```

use std::fmt;
use tracing::{Event, Subscriber};
use tracing_subscriber::fmt::{FmtContext, FormatEvent, FormatFields};
use tracing_subscriber::fmt::format::Writer;
use tracing_subscriber::registry::LookupSpan;

use super::depth::current_depth;
use super::kind::TraceKind;

/// VTR trace formatter with depth markers and semantic colors
///
/// Formats trace events with:
/// - Timestamp (HH:MM:SS.mmm)
/// - Depth tree prefix (│ │ │)
/// - Semantic marker (→ ← ◆ ? ! ● ✗)
/// - Module path and span name (function)
/// - Location (file:line)
/// - Event message and fields
pub struct VtrFormat {
    /// Show colors in output
    pub color: bool,
    /// Show file:line location
    pub show_location: bool,
    /// Show span name (function)
    pub show_span_name: bool,
}

impl VtrFormat {
    /// Create a new VTR formatter with defaults
    ///
    /// Default configuration:
    /// - Colors enabled
    /// - Location shown (file:line)
    /// - Span names shown (function names)
    pub fn new() -> Self {
        Self {
            color: true,
            show_location: true,
            show_span_name: true,
        }
    }

    /// Enable/disable color output
    ///
    /// When disabled, outputs plain text suitable for log files.
    /// When enabled, uses ANSI escape codes for semantic highlighting.
    pub fn with_color(mut self, color: bool) -> Self {
        self.color = color;
        self
    }

    /// Enable/disable location (file:line) in output
    ///
    /// Location helps situate traces in the codebase.
    /// Disable for cleaner output when debugging specific modules.
    pub fn with_location(mut self, show: bool) -> Self {
        self.show_location = show;
        self
    }

    /// Enable/disable span name (function) in output
    ///
    /// Span names show the function call hierarchy.
    /// Disable for more compact output.
    pub fn with_span_name(mut self, show: bool) -> Self {
        self.show_span_name = show;
        self
    }
}

impl Default for VtrFormat {
    fn default() -> Self {
        Self::new()
    }
}

impl<S, N> FormatEvent<S, N> for VtrFormat
where
    S: Subscriber + for<'a> LookupSpan<'a>,
    N: for<'a> FormatFields<'a> + 'static,
{
    fn format_event(
        &self,
        ctx: &FmtContext<'_, S, N>,
        mut writer: Writer<'_>,
        event: &Event<'_>,
    ) -> fmt::Result {
        use chrono::Local;

        let depth = current_depth();
        let metadata = event.metadata();

        // Timestamp (HH:MM:SS.mmm)
        let now = Local::now();
        write!(writer, "{} ", now.format("%H:%M:%S%.3f"))?;

        // Depth tree prefix
        write_depth_prefix(&mut writer, depth, self.color)?;

        // Extract kind from event fields if present, otherwise Event
        // TODO: Implement visitor to check for vtr.kind field
        let kind = extract_kind_from_event(event);

        // Semantic marker
        if self.color {
            write!(writer, "{}{}{} ", kind.color(), kind.marker(), "\x1b[0m")?;
        } else {
            let marker = kind.marker();
            if !marker.is_empty() {
                write!(writer, "{} ", marker)?;
            }
        }

        // Target (module path) - dim
        if self.color {
            write!(writer, "\x1b[2m{}\x1b[0m", metadata.target())?;
        } else {
            write!(writer, "{}", metadata.target())?;
        }

        // Span name (function) from current span
        if self.show_span_name {
            if let Some(scope) = ctx.event_scope() {
                for span in scope {
                    write!(writer, ":{}", span.name())?;
                }
            }
        }

        // Location (file:line)
        if self.show_location {
            if let (Some(file), Some(line)) = (metadata.file(), metadata.line()) {
                // Shorten path - just filename
                let filename = file.rsplit('/').next().unwrap_or(file);
                if self.color {
                    write!(writer, "\x1b[2m:{}:{}\x1b[0m", filename, line)?;
                } else {
                    write!(writer, ":{}:{}", filename, line)?;
                }
            }
        }

        write!(writer, " ")?;

        // Event message and fields
        ctx.field_format().format_fields(writer.by_ref(), event)?;

        writeln!(writer)
    }
}

/// Write the depth prefix (tree characters)
///
/// Renders the visual tree structure showing call depth:
/// ```text
/// depth 0: (no prefix)
/// depth 1: │
/// depth 2: │ │
/// depth 3: │ │ │
/// ```
///
/// The tree characters are rendered in dim gray to provide
/// structure without distraction.
fn write_depth_prefix(writer: &mut Writer<'_>, depth: u32, color: bool) -> fmt::Result {
    if depth == 0 {
        return Ok(());
    }

    // Color: dim gray for tree structure
    if color {
        write!(writer, "\x1b[90m")?;
    }

    // Draw vertical bars for parent depths
    for _ in 0..depth.saturating_sub(1) {
        write!(writer, "│ ")?;
    }

    // Final connector - just a bar (the kind marker handles enter/exit)
    if depth > 0 {
        write!(writer, "│")?;
    }

    if color {
        write!(writer, "\x1b[0m")?;
    }

    write!(writer, " ")
}

/// Visitor to extract TraceKind from event fields
///
/// Looks for a "vtr_kind" field set by semantic macros (state!, decision!, etc.)
/// and maps string values to the corresponding TraceKind variant.
struct KindVisitor {
    kind: Option<TraceKind>,
}

impl tracing::field::Visit for KindVisitor {
    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        if field.name() == "vtr_kind" {
            self.kind = Some(match value {
                "enter" => TraceKind::Enter,
                "exit" => TraceKind::Exit,
                "state" => TraceKind::State,
                "decision" => TraceKind::Decision,
                "boundary" => TraceKind::Boundary,
                "effect" => TraceKind::Effect,
                "checkpoint" => TraceKind::Checkpoint,
                "error" => TraceKind::Error,
                _ => TraceKind::Event,
            });
        }
    }

    fn record_debug(&mut self, _: &tracing::field::Field, _: &dyn std::fmt::Debug) {}
}

/// Extract TraceKind from event fields
///
/// Uses KindVisitor to check for a "vtr_kind" field set by semantic macros.
/// Returns TraceKind::Event as default if no kind field is present.
fn extract_kind_from_event(event: &Event<'_>) -> TraceKind {
    let mut visitor = KindVisitor { kind: None };
    event.record(&mut visitor);
    visitor.kind.unwrap_or(TraceKind::Event)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_creation() {
        let fmt = VtrFormat::new();
        assert!(fmt.color);
        assert!(fmt.show_location);
        assert!(fmt.show_span_name);
    }

    #[test]
    fn format_with_options() {
        let fmt = VtrFormat::new()
            .with_color(false)
            .with_location(false)
            .with_span_name(false);

        assert!(!fmt.color);
        assert!(!fmt.show_location);
        assert!(!fmt.show_span_name);
    }

    #[test]
    fn default_format() {
        let fmt = VtrFormat::default();
        assert!(fmt.color);
        assert!(fmt.show_location);
        assert!(fmt.show_span_name);
    }
}
