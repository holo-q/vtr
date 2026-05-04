//! VTR trace formatter - renders traces with depth markers and semantic highlighting
//!
//! Output format (with timestamp):
//! ```text
//! session.rs:connect:47          10:30:00.123 → XSession::connect display=":99"
//! session.rs:connect:52          10:30:00.124 │  ◆ Disconnected → Connecting
//! socket.rs:open_socket:23       10:30:00.125 │  │→ open_socket
//! socket.rs:open_socket:31       10:30:00.126 │  │← open_socket ok
//! ```
//!
//! Output format (journald - no timestamp):
//! ```text
//! session.rs:connect:47          → XSession::connect display=":99"
//! session.rs:connect:52          │  ◆ Disconnected → Connecting
//! socket.rs:open_socket:23       │  │→ open_socket
//! socket.rs:open_socket:31       │  │← open_socket ok
//! ```
//!
//! # Field Syntax Highlighting
//!
//! When color is enabled, field values are highlighted by type:
//! - Field names: cyan (`display=`)
//! - String values: green (`":99"`)
//! - Numeric values: yellow (`42`)
//! - Paths: magenta (`/tmp/x11-lock`)
//! - Booleans: green (true) / red (false)
//! - Errors: red bold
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

use nu_ansi_term::Color;
use std::fmt;
use tracing::{Event, Subscriber};
use tracing_subscriber::fmt::format::Writer;
use tracing_subscriber::fmt::{FmtContext, FormatEvent, FormatFields};
use tracing_subscriber::registry::LookupSpan;

use super::kind::TraceKind;

/// Fixed width for location column (file:function:line)
/// This ensures all log lines align nicely for easy scanning.
/// 32 chars accommodates typical filename:function:line combos.
const LOCATION_WIDTH: usize = 32;

/// VTR trace formatter with depth markers and semantic colors
///
/// Formats trace events with:
/// - Location (file:line) - FIRST, fixed-width for alignment
/// - Timestamp (HH:MM:SS.mmm) - optional, skip for journald
/// - Depth tree prefix (│ │ │)
/// - Semantic marker (→ ← ◆ ? ! ● ✗)
/// - Module path and span name (function)
/// - Event message and fields
pub struct VtrFormat {
    /// Show colors in output
    pub color: bool,
    /// Show file:line location
    pub show_location: bool,
    /// Show span name (function)
    pub show_span_name: bool,
    /// Show timestamp (disable for journald which adds its own)
    pub show_timestamp: bool,
    /// Fixed width for location column (file:line)
    pub location_width: usize,
}

impl VtrFormat {
    /// Create a new VTR formatter with defaults
    ///
    /// Default configuration:
    /// - Colors enabled
    /// - Location shown (file:function:line)
    /// - Span names shown (function names)
    /// - Timestamp shown (disable for journald)
    /// - Location width: 32 chars
    pub fn new() -> Self {
        Self {
            color: true,
            show_location: true,
            show_span_name: true,
            show_timestamp: true,
            location_width: LOCATION_WIDTH,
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

    /// Enable/disable timestamp in output
    ///
    /// When disabled, omits the HH:MM:SS.mmm prefix.
    /// Disable for journald/systemd which adds its own timestamp.
    pub fn with_timestamp(mut self, show: bool) -> Self {
        self.show_timestamp = show;
        self
    }

    /// Set fixed width for location column
    ///
    /// The location (file:function:line) is padded/truncated to this width.
    /// Choose based on your typical filename and function name lengths.
    /// Default: 32 chars (e.g., "fingerprint.rs:extract_data:142")
    pub fn with_location_width(mut self, width: usize) -> Self {
        self.location_width = width;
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

        // Use span ancestry for depth (async-safe) instead of thread-local storage.
        // Thread-local breaks when tokio tasks migrate between threads.
        let depth = ctx.event_scope().map_or(0, |scope| scope.count()) as u32;
        let metadata = event.metadata();

        // 1. Location (file:function:line) FIRST - fixed width for alignment
        // This comes before indentation so all locations align in a column
        if self.show_location {
            // Get the innermost span name (usually the function name from #[instrument])
            let span_name = ctx
                .event_scope()
                .and_then(|scope| scope.into_iter().next())
                .map(|span| span.name());

            if let (Some(file), Some(line)) = (metadata.file(), metadata.line()) {
                let location = format_location(file, span_name, line, self.location_width);
                if self.color {
                    write!(writer, "\x1b[2m{}\x1b[0m ", location)?;
                } else {
                    write!(writer, "{} ", location)?;
                }
            } else {
                // No location info - pad with spaces for alignment
                write!(writer, "{:width$} ", "", width = self.location_width)?;
            }
        }

        // 2. Timestamp (HH:MM:SS.mmm) - optional, skip for journald
        if self.show_timestamp {
            let now = Local::now();
            write!(writer, "{} ", now.format("%H:%M:%S%.3f"))?;
        }

        // 3. Depth tree prefix
        write_depth_prefix(&mut writer, depth, self.color)?;

        // Extract kind from event fields if present, otherwise Event
        let kind = extract_kind_from_event(event);

        // Check if this is a VTR semantic macro event
        // ALL VTR macros (scope!, state!, effect!, boundary!, checkpoint!, decision!)
        // include their marker in the message, so we skip adding it here to avoid duplication.
        // Targets: vtr::scope, vtr::state, vtr::effect, vtr::boundary, vtr::checkpoint, vtr::decision
        let is_vtr_macro = metadata.target().starts_with("vtr::");

        // 4. Semantic marker - skip for VTR macro events (message already has marker)
        if !is_vtr_macro {
            if self.color {
                write!(writer, "{}{}{} ", kind.color(), kind.marker(), "\x1b[0m")?;
            } else {
                let marker = kind.marker();
                if !marker.is_empty() {
                    write!(writer, "{} ", marker)?;
                }
            }
        }

        // 5. Skip target:span prefix - it's noise
        // - file:line already situates us in code
        // - depth markers show structure
        // - semantic marker tells event type
        // - message content is sufficient
        //
        // The show_span_name option is kept for future use but currently unused.
        // We let the semantic marker + message tell the complete story.
        let _ = self.show_span_name; // suppress unused warning

        // Event message and fields with syntax highlighting
        // We use our custom visitor for colorized field output instead of the default
        let mut visitor = SyntaxHighlightVisitor {
            writer: &mut writer,
            is_first: true,
            color: self.color,
        };
        event.record(&mut visitor);

        writeln!(writer)
    }
}

/// Maximum length for string/debug values before truncation with ellipsis.
/// Long values are shown as: `first_N_chars [..] last_M_chars`
const MAX_VALUE_LENGTH: usize = 60;
const ELLIPSIS_HEAD: usize = 35;
const ELLIPSIS_TAIL: usize = 20;

/// Truncate a string if too long, adding ellipsis in the middle.
/// Returns the original string if short enough.
fn truncate_value(s: &str) -> std::borrow::Cow<'_, str> {
    if s.len() <= MAX_VALUE_LENGTH {
        return std::borrow::Cow::Borrowed(s);
    }

    // Find safe UTF-8 boundaries
    let head_end = s
        .char_indices()
        .take_while(|(i, _)| *i < ELLIPSIS_HEAD)
        .last()
        .map(|(i, c)| i + c.len_utf8())
        .unwrap_or(ELLIPSIS_HEAD.min(s.len()));

    let tail_start = s.len().saturating_sub(ELLIPSIS_TAIL);
    let tail_start = s[tail_start..]
        .char_indices()
        .next()
        .map(|(i, _)| tail_start + i)
        .unwrap_or(tail_start);

    std::borrow::Cow::Owned(format!("{} [..] {}", &s[..head_end], &s[tail_start..]))
}

/// VTR internal fields to filter from output.
/// These are emitted by semantic macros (boundary!, state!, effect!, etc.)
/// but duplicate information already present in the message itself.
const VTR_INTERNAL_FIELDS: &[&str] = &[
    "vtr_kind",    // Event type marker (already shown as semantic symbol)
    "system",      // From boundary! - already in message "system::operation"
    "operation",   // From boundary!/effect! - already in message
    "effect_type", // From effect! - already in message "! type::operation"
    "from",        // From state! - already in message "from -> to"
    "to",          // From state! - already in message
    "machine",     // From state! - state machine name
    "name",        // From checkpoint!/decision! - already in message
    "condition",   // From decision! - already in message
    "chose",       // From decision! - already in message
    "scope",       // From scope! - already in message
    "duration_ms", // From scope! - already in message
];

/// Check if a field name is a VTR internal field that should be filtered
#[inline]
fn is_vtr_internal_field(name: &str) -> bool {
    VTR_INTERNAL_FIELDS.contains(&name)
}

/// Field visitor that applies syntax highlighting to field values
///
/// Highlights different value types with distinct colors:
/// - Field names: cyan
/// - String values: green
/// - Numeric values: yellow
/// - Paths (containing '/'): magenta
/// - Booleans: green (true) / red (false)
/// - Errors: red bold
struct SyntaxHighlightVisitor<'a, 'w> {
    writer: &'a mut Writer<'w>,
    is_first: bool,
    color: bool,
}

impl<'a, 'w> SyntaxHighlightVisitor<'a, 'w> {
    /// Write a field with name=value syntax and appropriate highlighting
    fn write_field<F>(&mut self, name: &str, value_writer: F) -> fmt::Result
    where
        F: FnOnce(&mut Writer<'_>, bool) -> fmt::Result,
    {
        // "message" field is special - render without name= prefix
        if name == "message" {
            if !self.is_first {
                write!(self.writer, " ")?;
            }
            self.is_first = false;
            return value_writer(self.writer, self.color);
        }

        // Skip VTR internal fields - they duplicate info already in the message
        // This reduces output from:
        //   "system::operation system="foo" operation="bar" socket="..."
        // to:
        //   "system::operation socket="..."
        if is_vtr_internal_field(name) {
            return Ok(());
        }

        // User-provided fields: name=value with cyan field name
        if !self.is_first {
            write!(self.writer, " ")?;
        }
        self.is_first = false;

        if self.color {
            write!(self.writer, "{}=", Color::Cyan.paint(name))?;
        } else {
            write!(self.writer, "{}=", name)?;
        }
        value_writer(self.writer, self.color)
    }
}

impl<'a, 'w> tracing::field::Visit for SyntaxHighlightVisitor<'a, 'w> {
    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        let name = field.name();
        let _ = self.write_field(name, |w, color| {
            // "message" field is the main log message - render without quotes, no truncation
            if name == "message" {
                write!(w, "{}", value)
            } else {
                // Truncate long string values
                let truncated = truncate_value(value);
                if color {
                    // String values in green with quotes
                    write!(w, "{}", Color::Green.paint(format!("\"{}\"", truncated)))
                } else {
                    write!(w, "\"{}\"", truncated)
                }
            }
        });
    }

    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn fmt::Debug) {
        let _ = self.write_field(field.name(), |w, color| {
            let formatted = format!("{:?}", value);
            // Truncate long debug values
            let truncated = truncate_value(&formatted);
            if color {
                // Detect if it looks like a path (contains '/' and no spaces)
                if truncated.contains('/') && !truncated.contains(' ') {
                    write!(w, "{}", Color::Magenta.paint(truncated.as_ref()))
                } else if truncated.starts_with('"') {
                    // String - green
                    write!(w, "{}", Color::Green.paint(truncated.as_ref()))
                } else {
                    // Other debug values - default
                    write!(w, "{}", truncated)
                }
            } else {
                write!(w, "{}", truncated)
            }
        });
    }

    fn record_i64(&mut self, field: &tracing::field::Field, value: i64) {
        let _ = self.write_field(field.name(), |w, color| {
            if color {
                write!(w, "{}", Color::Yellow.paint(value.to_string()))
            } else {
                write!(w, "{}", value)
            }
        });
    }

    fn record_u64(&mut self, field: &tracing::field::Field, value: u64) {
        let _ = self.write_field(field.name(), |w, color| {
            if color {
                write!(w, "{}", Color::Yellow.paint(value.to_string()))
            } else {
                write!(w, "{}", value)
            }
        });
    }

    fn record_i128(&mut self, field: &tracing::field::Field, value: i128) {
        let _ = self.write_field(field.name(), |w, color| {
            if color {
                write!(w, "{}", Color::Yellow.paint(value.to_string()))
            } else {
                write!(w, "{}", value)
            }
        });
    }

    fn record_u128(&mut self, field: &tracing::field::Field, value: u128) {
        let _ = self.write_field(field.name(), |w, color| {
            if color {
                write!(w, "{}", Color::Yellow.paint(value.to_string()))
            } else {
                write!(w, "{}", value)
            }
        });
    }

    fn record_f64(&mut self, field: &tracing::field::Field, value: f64) {
        let _ = self.write_field(field.name(), |w, color| {
            if color {
                write!(w, "{}", Color::Yellow.paint(value.to_string()))
            } else {
                write!(w, "{}", value)
            }
        });
    }

    fn record_bool(&mut self, field: &tracing::field::Field, value: bool) {
        let _ = self.write_field(field.name(), |w, color| {
            if color {
                let painted = if value {
                    Color::Green.paint(value.to_string())
                } else {
                    Color::Red.paint(value.to_string())
                };
                write!(w, "{}", painted)
            } else {
                write!(w, "{}", value)
            }
        });
    }

    fn record_error(
        &mut self,
        field: &tracing::field::Field,
        value: &(dyn std::error::Error + 'static),
    ) {
        let _ = self.write_field(field.name(), |w, color| {
            if color {
                write!(w, "{}", Color::Red.bold().paint(value.to_string()))
            } else {
                write!(w, "{}", value)
            }
        });
    }
}

/// Format location with fixed width and smart truncation
///
/// Format: `filename:function:line` (function omitted if None)
///
/// Priority for preservation (highest to lowest):
/// 1. Line number - always preserved in full
/// 2. Filename - preserved if possible, critical for locating code
/// 3. Function name - truncated first with `~` prefix, or dropped entirely
///
/// Examples (width=32):
/// - `daemon.rs:main:142` → `daemon.rs:main:142              ` (padded)
/// - `scrollparse.rs:detect_activity_state:1198` → `scrollparse.rs:~state:1198` (func truncated)
/// - `fingerprint.rs:extract:42` → `fingerprint.rs:extract:42` (fits)
/// - Very long filename: `~filename.rs:1234` (func dropped, filename truncated)
fn format_location(file: &str, func: Option<&str>, line: u32, width: usize) -> String {
    // Get just the filename (no path)
    let filename = file.rsplit('/').next().unwrap_or(file);
    let line_str = line.to_string();

    // Build full location string
    let full = match func {
        Some(f) => format!("{}:{}:{}", filename, f, line_str),
        None => format!("{}:{}", filename, line_str),
    };

    if full.len() <= width {
        // Fits - pad to fixed width
        format!("{:width$}", full, width = width)
    } else {
        // Too long - need to truncate
        // Priority: preserve line, then filename, then function
        // Filename is more important than function for locating code
        let line_suffix = format!(":{}", line_str);
        let line_suffix_len = line_suffix.len();

        match func {
            Some(f) => {
                // Have function name - try to fit filename:function:line
                // Strategy: give filename full space, truncate function first

                let available = width.saturating_sub(line_suffix_len);

                if available <= 1 {
                    // Extreme case - just show line number
                    format!("{:>width$}", line_suffix, width = width)
                } else if filename.len() + 1 >= available {
                    // Filename alone needs truncation, drop function entirely
                    // Show: ~filename:line
                    let fname_space = available.saturating_sub(1); // -1 for ~
                    let fname_end = &filename[filename.len().saturating_sub(fname_space)..];
                    format!("~{}{}", fname_end, line_suffix)
                } else {
                    // Filename fits, see how much room for function
                    // Format: filename:~func:line or filename:func:line
                    let func_available = available - filename.len() - 1; // -1 for :

                    if func_available >= f.len() {
                        // Function fits fully (shouldn't happen - we'd have fit above)
                        format!("{}:{}{}", filename, f, line_suffix)
                    } else if func_available >= 2 {
                        // Room for truncated function: filename:~fn:line
                        let func_space = func_available.saturating_sub(1); // -1 for ~
                        let func_end = &f[f.len().saturating_sub(func_space)..];
                        format!("{}:~{}{}", filename, func_end, line_suffix)
                    } else {
                        // No room for function, just filename:line
                        format!("{}{}", filename, line_suffix)
                    }
                }
            }
            None => {
                // No function name - just filename:line
                let ellipsis_len = 1; // "~"
                let available_for_filename = width.saturating_sub(line_suffix_len + ellipsis_len);

                if available_for_filename > 0 {
                    let start = filename.len().saturating_sub(available_for_filename);
                    let truncated = &filename[start..];
                    format!("~{}{}", truncated, line_suffix)
                } else {
                    format!("{:>width$}", line_suffix, width = width)
                }
            }
        }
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
                "enter" | "scope_enter" => TraceKind::Enter,
                "exit" | "scope_exit" => TraceKind::Exit,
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
        assert!(fmt.show_timestamp);
    }

    #[test]
    fn format_with_options() {
        let fmt = VtrFormat::new()
            .with_color(false)
            .with_location(false)
            .with_span_name(false)
            .with_timestamp(false);

        assert!(!fmt.color);
        assert!(!fmt.show_location);
        assert!(!fmt.show_span_name);
        assert!(!fmt.show_timestamp);
    }

    #[test]
    fn default_format() {
        let fmt = VtrFormat::default();
        assert!(fmt.color);
        assert!(fmt.show_location);
        assert!(fmt.show_span_name);
        assert!(fmt.show_timestamp);
    }

    #[test]
    fn journald_format() {
        // For journald, disable timestamp (journald adds its own)
        let fmt = VtrFormat::new().with_timestamp(false);

        assert!(fmt.color);
        assert!(fmt.show_location);
        assert!(fmt.show_span_name);
        assert!(!fmt.show_timestamp);
    }

    #[test]
    fn location_fits_no_func() {
        // Short filename fits within width (no function)
        let loc = format_location("daemon.rs", None, 142, 20);
        assert_eq!(loc.len(), 20);
        assert!(loc.starts_with("daemon.rs:142"));
    }

    #[test]
    fn location_fits_with_func() {
        // filename:function:line fits within width
        let loc = format_location("daemon.rs", Some("main"), 142, 25);
        assert_eq!(loc.len(), 25);
        assert!(loc.starts_with("daemon.rs:main:142"));
    }

    #[test]
    fn location_truncated_no_func() {
        // Long filename gets truncated with ~ prefix
        let loc = format_location("very_long_filename_here.rs", None, 42, 20);
        assert_eq!(loc.len(), 20);
        assert!(loc.starts_with("~"));
        assert!(loc.ends_with(":42"));
    }

    #[test]
    fn location_truncated_with_func() {
        // Long filename:func:line - function truncated first, filename preserved
        let loc = format_location("fingerprint.rs", Some("extract"), 42, 22);
        assert_eq!(loc.len(), 22);
        assert!(loc.starts_with("fingerprint.rs:")); // filename preserved
        assert!(loc.ends_with(":42")); // line preserved
        assert!(loc.contains("~")); // function truncated
    }

    #[test]
    fn location_preserves_line() {
        // Line number is always preserved
        let loc = format_location("x.rs", None, 99999, 15);
        assert!(loc.contains(":99999"));
    }

    #[test]
    fn location_preserves_line_with_func() {
        // Line number is always preserved even with function
        let loc = format_location("x.rs", Some("f"), 99999, 15);
        assert!(loc.contains(":99999"));
    }

    #[test]
    fn location_with_path() {
        // Full path gets stripped to filename
        let loc = format_location("/home/user/project/src/module/file.rs", None, 10, 20);
        assert!(loc.starts_with("file.rs:10"));
        assert!(!loc.contains("module"));
    }
}
