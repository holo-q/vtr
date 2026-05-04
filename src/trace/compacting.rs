//! Compacting stderr layer - consolidates consecutive duplicate log entries
//!
//! When the same log statement fires rapidly (e.g., in a polling loop), this layer
//! collapses them into a single entry with a count indicator:
//!
//! ```text
//! // Instead of:
//! kitty.rs:poll:73 │ ┃ kitty::get-text socket="..."
//! kitty.rs:poll:73 │ ┃ kitty::get-text socket="..."
//! kitty.rs:poll:73 │ ┃ kitty::get-text socket="..."
//!
//! // You see:
//! kitty.rs:poll:73 │ ┃ ×3 kitty::get-text socket="..."
//! ```
//!
//! ## Compaction Key
//!
//! Entries are considered "duplicate" if they share the same:
//! - Source file
//! - Line number
//! - VTR kind (from target prefix like "vtr" or semantic marker in message)
//!
//! This groups entries by *code location* + *semantic marker type*, not by message content.
//! Two calls to `tracing::info!` on different lines will NOT be compacted together.
//!
//! ## Count Position
//!
//! The count indicator `×N` appears AFTER the VTR marker but BEFORE the message content.
//! This keeps the marker visually anchored at the depth prefix while showing repetition:
//!
//! ```text
//! location          depth  marker  count  content
//! kitty.rs:poll:73  │      ┃       ×5     kitty::get-text socket="..."
//! ```
//!
//! ## Flush Triggers
//!
//! The pending entry is flushed when:
//! - A different compaction key arrives
//! - 100ms passes since the first event in the group (prevents stale buffering)
//! - `flush()` is called explicitly

use std::fmt::Write as FmtWrite;
use std::io::Write;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tracing::field::{Field, Visit};
use tracing::{Event, Subscriber};
use tracing_subscriber::layer::Context;
use tracing_subscriber::registry::LookupSpan;
use tracing_subscriber::Layer;

/// Maximum time to hold a pending entry before auto-flushing (100ms)
/// This prevents log entries from appearing "late"
const FLUSH_TIMEOUT: Duration = Duration::from_millis(100);

/// VTR semantic markers and their kind names
/// Used for compaction key extraction and marker splitting
const VTR_MARKERS: &[(&str, &str)] = &[
    ("┃", "boundary"),    // External domain crossing
    ("!", "effect"),      // Side effect
    ("●", "checkpoint"),  // Milestone reached
    ("◆", "state"),       // State machine transition
    ("?", "decision"),    // Branch point
    ("→", "scope_enter"), // Scope entry
    ("←", "scope_exit"),  // Scope exit
    ("✗", "error"),       // Error occurred
    ("┊", "enter"),       // Legacy enter marker
];

/// Compacting stderr layer that consolidates consecutive duplicate log entries.
///
/// Like VtrLayer, but outputs to stderr with VTR-style formatting
/// (depth markers, semantic colors, location info). Designed for daemons that
/// write to stderr (captured by systemd → journald).
///
/// # Example output
///
/// ```text
/// kitty.rs:poll_background:73 │ ┃ ×5 kitty::get-text socket="..."
/// ```
pub struct CompactingStderrLayer {
    buffer: Mutex<StderrCompactionBuffer>,
    /// Use ANSI colors in output
    color: bool,
    /// Optional context field name to extract from span ancestry (e.g., "kitty_id")
    /// When set, displays as a fixed-width column after location
    context_field: Option<String>,
    /// Width of the context column (default: 4)
    context_width: usize,
    /// Placeholder for missing context (default: "--")
    context_placeholder: String,
}

/// Internal buffer for stderr compaction
struct StderrCompactionBuffer {
    pending: Option<StderrPendingEntry>,
}

/// A buffered stderr entry with separated components for count insertion
struct StderrPendingEntry {
    key: CompactionKey,
    /// Location prefix (file:func:line with formatting)
    location_prefix: String,
    /// Optional context value (e.g., pane ID)
    context: Option<String>,
    /// Span nesting depth
    depth: u32,
    /// VTR marker if present (e.g., "┃ " or "● "), includes trailing space
    marker: Option<String>,
    /// Message content (without VTR marker prefix)
    message: String,
    count: u32,
    first_seen: Instant,
}

/// Key for determining if two entries should be compacted together
#[derive(PartialEq, Eq, Clone, Debug)]
struct CompactionKey {
    file: String,
    line: u32,
    vtr_kind: String,
}

impl CompactingStderrLayer {
    /// Create a new compacting stderr layer
    pub fn new() -> Self {
        Self {
            buffer: Mutex::new(StderrCompactionBuffer { pending: None }),
            color: true,
            context_field: None,
            context_width: 4,
            context_placeholder: "--".to_string(),
        }
    }

    /// Enable or disable ANSI color output
    pub fn with_color(mut self, color: bool) -> Self {
        self.color = color;
        self
    }

    /// Set a context field to extract from span ancestry
    ///
    /// When set, the layer will walk up the span tree looking for this field
    /// and display its value as a fixed-width column after the location.
    ///
    /// # Example
    ///
    /// ```ignore
    /// let layer = CompactingStderrLayer::new()
    ///     .with_context_field("kitty_id");
    ///
    /// // Output:
    /// // kitty.rs:poll:73  42   │ ┃ kitty::get-text
    /// // daemon.rs:init:5  --   │ startup complete
    /// ```
    pub fn with_context_field(mut self, field_name: impl Into<String>) -> Self {
        self.context_field = Some(field_name.into());
        self
    }

    /// Set the width of the context column (default: 4)
    pub fn with_context_width(mut self, width: usize) -> Self {
        self.context_width = width;
        self
    }

    /// Set the placeholder for missing context (default: "--")
    pub fn with_context_placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.context_placeholder = placeholder.into();
        self
    }

    /// Flush any pending entry to stderr
    pub fn flush(&self) {
        let mut buffer = self.buffer.lock().unwrap();
        if let Some(pending) = buffer.pending.take() {
            self.emit_entry(&pending);
        }
    }

    /// Emit a pending entry to stderr
    ///
    /// Output format: location ctx depth marker count content
    /// Count appears AFTER the VTR marker for clean visual grouping
    fn emit_entry(&self, entry: &StderrPendingEntry) {
        use std::fmt::Write;

        let mut line = String::new();

        // 1. Location prefix (already formatted)
        let _ = write!(line, "{}", entry.location_prefix);

        // 2. Context column (if configured)
        if self.context_field.is_some() {
            let ctx_str = entry
                .context
                .as_deref()
                .unwrap_or(&self.context_placeholder);
            // Truncate or pad to fixed width
            let display: String = if ctx_str.len() > self.context_width {
                ctx_str.chars().take(self.context_width).collect()
            } else {
                format!("{:>width$}", ctx_str, width = self.context_width)
            };

            if self.color {
                // Cyan for context, dim if placeholder
                if entry.context.is_some() {
                    let _ = write!(line, "\x1b[36m{}\x1b[0m ", display);
                } else {
                    let _ = write!(line, "\x1b[90m{}\x1b[0m ", display);
                }
            } else {
                let _ = write!(line, "{} ", display);
            }
        }

        // 3. Depth prefix
        write_depth_prefix_to_string(&mut line, entry.depth, self.color);

        // 4. Marker (if present) - comes before count
        if let Some(ref marker) = entry.marker {
            let _ = write!(line, "{}", marker);
        }

        // 5. Count (if compacted) - comes after marker, before content
        if entry.count > 1 {
            if self.color {
                let _ = write!(line, "\x1b[33m×{}\x1b[0m ", entry.count);
            } else {
                let _ = write!(line, "×{} ", entry.count);
            }
        }

        // 6. Message content
        let _ = write!(line, "{}\n", entry.message);

        let _ = std::io::stderr().write_all(line.as_bytes());
    }

    /// Format an event, returning components separately for compaction
    ///
    /// Returns (location_prefix, context, depth, marker, message)
    fn format_event_parts<S>(
        &self,
        event: &Event<'_>,
        ctx: &Context<'_, S>,
    ) -> (String, Option<String>, u32, Option<String>, String)
    where
        S: Subscriber + for<'a> LookupSpan<'a>,
    {
        use std::fmt::Write;

        let metadata = event.metadata();

        // 1. Location (file:function:line) - fixed width
        let mut location_prefix = String::new();
        let span_name = ctx
            .event_scope(event)
            .and_then(|scope| scope.into_iter().next())
            .map(|span| span.name());

        if let (Some(file), Some(line)) = (metadata.file(), metadata.line()) {
            let location = format_location(file, span_name, line, 32);
            if self.color {
                let _ = write!(location_prefix, "\x1b[2m{}\x1b[0m ", location);
            } else {
                let _ = write!(location_prefix, "{} ", location);
            }
        }

        // 2. Context field extraction (if configured)
        let context = self.context_field.as_ref().and_then(|field_name| {
            // First check the event's own fields
            let mut event_visitor = ContextFieldVisitor::new(field_name);
            event.record(&mut event_visitor);
            if let Some(value) = event_visitor.value {
                return Some(value);
            }

            // Walk up span ancestry looking for the field
            if let Some(scope) = ctx.event_scope(event) {
                for span in scope {
                    // Check span's recorded fields via extensions
                    if let Some(fields) = span.extensions().get::<RecordedFields>() {
                        if let Some(value) = fields.get(field_name) {
                            return Some(value.clone());
                        }
                    }
                }
            }
            None
        });

        // 3. Depth (stored separately for count insertion point)
        let depth = ctx.event_scope(event).map_or(0, |scope| scope.count()) as u32;

        // 4. Message and marker (extracted separately for count positioning)
        let mut visitor = VtrMessageVisitor::new(self.color);
        event.record(&mut visitor);
        let (marker, message) = visitor.into_formatted();

        (location_prefix, context, depth, marker, message)
    }
}

impl Default for CompactingStderrLayer {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for CompactingStderrLayer {
    fn drop(&mut self) {
        self.flush();
    }
}

impl<S> Layer<S> for CompactingStderrLayer
where
    S: Subscriber + for<'a> LookupSpan<'a>,
{
    fn on_new_span(
        &self,
        attrs: &tracing::span::Attributes<'_>,
        id: &tracing::span::Id,
        ctx: Context<'_, S>,
    ) {
        // Record span fields for context extraction
        if self.context_field.is_some() {
            if let Some(span) = ctx.span(id) {
                let mut fields = RecordedFields::new();
                attrs.record(&mut fields);
                span.extensions_mut().insert(fields);
            }
        }
    }

    fn on_record(
        &self,
        id: &tracing::span::Id,
        values: &tracing::span::Record<'_>,
        ctx: Context<'_, S>,
    ) {
        // Update recorded fields when span records new values
        if self.context_field.is_some() {
            if let Some(span) = ctx.span(id) {
                let mut extensions = span.extensions_mut();
                if let Some(fields) = extensions.get_mut::<RecordedFields>() {
                    values.record(fields);
                }
            }
        }
    }

    fn on_event(&self, event: &Event<'_>, ctx: Context<'_, S>) {
        let metadata = event.metadata();

        // Build compaction key
        let file = metadata.file().unwrap_or("unknown").to_string();
        let line = metadata.line().unwrap_or(0);

        // Extract VTR kind from message for compaction key
        let mut msg_visitor = MessageVisitor::new();
        event.record(&mut msg_visitor);
        let vtr_kind = extract_vtr_kind(metadata.target(), msg_visitor.raw_message());

        let key = CompactionKey {
            file,
            line,
            vtr_kind,
        };

        // Format the event into parts (marker extracted separately for count positioning)
        let (location_prefix, context, depth, marker, message) =
            self.format_event_parts(event, &ctx);

        let mut buffer = self.buffer.lock().unwrap();

        // Check pending entry
        if let Some(ref mut pending) = buffer.pending {
            // Timeout check
            if pending.first_seen.elapsed() >= FLUSH_TIMEOUT {
                let old = buffer.pending.take().unwrap();
                self.emit_entry(&old);
                buffer.pending = Some(StderrPendingEntry {
                    key,
                    location_prefix,
                    context,
                    depth,
                    marker,
                    message,
                    count: 1,
                    first_seen: Instant::now(),
                });
                return;
            }

            // Key match check
            if pending.key == key {
                pending.count += 1;
                return;
            } else {
                let old = buffer.pending.take().unwrap();
                self.emit_entry(&old);
            }
        }

        // Start new pending
        buffer.pending = Some(StderrPendingEntry {
            key,
            location_prefix,
            context,
            depth,
            marker,
            message,
            count: 1,
            first_seen: Instant::now(),
        });
    }
}

// ═══════════════════════════════════════════════════════════════════════════════
// Helper Functions
// ═══════════════════════════════════════════════════════════════════════════════

/// Extract VTR kind from event metadata
///
/// Checks in order:
/// 1. Target contains "vtr" -> extract semantic marker from message prefix
/// 2. Message starts with VTR marker (┃ ! ● ◆ ? → ✗) -> use marker
/// 3. Empty string (no VTR kind)
fn extract_vtr_kind(target: &str, message: &str) -> String {
    // If target explicitly contains "vtr", look for marker in message
    if target.contains("vtr") {
        for (marker, kind) in VTR_MARKERS {
            if message.trim_start().starts_with(marker) {
                return kind.to_string();
            }
        }
        return "vtr".to_string();
    }

    // Check message prefix for VTR markers even without vtr target
    for (marker, kind) in VTR_MARKERS {
        if message.trim_start().starts_with(marker) {
            return kind.to_string();
        }
    }

    String::new()
}

/// Transform a string value for display
///
/// Applies automatic transformations to reduce noise:
/// - `Some("value")` → `value`
/// - `None` → `-`
/// - `/long/path/to/file.txt` → `file.txt` (paths shortened to basename)
///
/// These transformations happen automatically without requiring annotations.
fn transform_value(s: &str) -> String {
    let s = s.trim();

    // Strip Some(...) wrapper
    if s.starts_with("Some(") && s.ends_with(')') {
        let inner = &s[5..s.len() - 1];
        // Remove quotes if present
        let inner = inner.trim();
        let inner = if inner.starts_with('"') && inner.ends_with('"') && inner.len() >= 2 {
            &inner[1..inner.len() - 1]
        } else {
            inner
        };
        return transform_value(inner); // Recurse to handle nested or path
    }

    // Replace None with dash
    if s == "None" {
        return "-".to_string();
    }

    // Shorten absolute paths to basename
    if s.starts_with('/') && s.contains('/') && !s.contains(' ') {
        if let Some(basename) = s.rsplit('/').next() {
            if !basename.is_empty() {
                return basename.to_string();
            }
        }
    }

    s.to_string()
}

/// Format location string with smart truncation (mirrors vtr/format.rs)
fn format_location(file: &str, func: Option<&str>, line: u32, width: usize) -> String {
    let filename = file.rsplit('/').next().unwrap_or(file);
    let line_str = line.to_string();

    let full = match func {
        Some(f) => format!("{}:{}:{}", filename, f, line_str),
        None => format!("{}:{}", filename, line_str),
    };

    if full.len() <= width {
        format!("{:width$}", full, width = width)
    } else {
        // Truncate function name first, then filename
        let line_suffix = format!(":{}", line_str);
        let available = width.saturating_sub(line_suffix.len());

        match func {
            Some(f) if filename.len() + 1 < available => {
                let func_space = available - filename.len() - 2; // -2 for : and ~
                if func_space >= 2 {
                    let func_end = &f[f.len().saturating_sub(func_space)..];
                    format!("{}:~{}{}", filename, func_end, line_suffix)
                } else {
                    format!("{}{}", filename, line_suffix)
                }
            }
            _ => {
                let fname_space = available.saturating_sub(1);
                let fname_end = &filename[filename.len().saturating_sub(fname_space)..];
                format!("~{}{}", fname_end, line_suffix)
            }
        }
    }
}

/// Write depth prefix to string
fn write_depth_prefix_to_string(output: &mut String, depth: u32, color: bool) {
    use std::fmt::Write;

    if depth == 0 {
        return;
    }

    if color {
        let _ = write!(output, "\x1b[90m");
    }

    for _ in 0..depth.saturating_sub(1) {
        let _ = write!(output, "│ ");
    }
    if depth > 0 {
        let _ = write!(output, "│");
    }

    if color {
        let _ = write!(output, "\x1b[0m");
    }

    let _ = write!(output, " ");
}

// ═══════════════════════════════════════════════════════════════════════════════
// Visitors
// ═══════════════════════════════════════════════════════════════════════════════

/// Simple message visitor for extracting raw message (used for compaction key)
struct MessageVisitor {
    message: String,
}

impl MessageVisitor {
    fn new() -> Self {
        Self {
            message: String::new(),
        }
    }

    fn raw_message(&self) -> &str {
        &self.message
    }
}

impl Visit for MessageVisitor {
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "message" {
            self.message = value.to_string();
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            self.message = format!("{:?}", value);
        }
    }
}

/// VTR-aware message visitor with syntax highlighting
struct VtrMessageVisitor {
    message: String,
    fields: String,
    color: bool,
}

impl VtrMessageVisitor {
    fn new(color: bool) -> Self {
        Self {
            message: String::new(),
            fields: String::new(),
            color,
        }
    }

    /// Convert to (marker, content) pair
    ///
    /// If the message starts with a VTR marker, extracts it separately.
    /// Marker includes trailing space (e.g., "┃ ").
    fn into_formatted(self) -> (Option<String>, String) {
        let message = &self.message;

        // Check if message starts with a VTR marker
        for (marker, _kind) in VTR_MARKERS {
            if message.starts_with(marker) {
                // Extract marker + trailing space
                let marker_len = marker.len();
                let rest_start =
                    if message.len() > marker_len && message.as_bytes()[marker_len] == b' ' {
                        marker_len + 1
                    } else {
                        marker_len
                    };

                let marker_part = format!("{} ", marker);
                let content = message[rest_start..].to_string();

                let full_content = if self.fields.is_empty() {
                    content
                } else {
                    format!("{} {}", content, self.fields)
                };

                return (Some(marker_part), full_content);
            }
        }

        // No marker found
        let full_content = if self.fields.is_empty() {
            self.message
        } else {
            format!("{} {}", self.message, self.fields)
        };

        (None, full_content)
    }

    fn should_skip_field(name: &str) -> bool {
        // Skip VTR internal fields (mirrors vtr/format.rs VTR_INTERNAL_FIELDS)
        matches!(
            name,
            "vtr_kind"
                | "system"
                | "operation"
                | "effect_type"
                | "from"
                | "to"
                | "machine"
                | "name"
                | "condition"
                | "chose"
                | "scope"
                | "duration_ms"
        )
    }
}

impl Visit for VtrMessageVisitor {
    fn record_str(&mut self, field: &Field, value: &str) {
        use std::fmt::Write;

        if field.name() == "message" {
            self.message = value.to_string();
        } else if !Self::should_skip_field(field.name()) {
            // Transform value: strip Some(...), shorten paths
            let value = transform_value(value);

            if !self.fields.is_empty() {
                self.fields.push(' ');
            }
            if self.color {
                // Cyan field name, green value
                let _ = write!(
                    self.fields,
                    "\x1b[36m{}\x1b[0m=\"\x1b[32m{}\x1b[0m\"",
                    field.name(),
                    value
                );
            } else {
                let _ = write!(self.fields, "{}=\"{}\"", field.name(), value);
            }
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        use std::fmt::Write;

        if field.name() == "message" {
            self.message = format!("{:?}", value);
        } else if !Self::should_skip_field(field.name()) {
            // Format first, then transform: strip Some(...), shorten paths
            let formatted = format!("{:?}", value);
            let value = transform_value(&formatted);

            if !self.fields.is_empty() {
                self.fields.push(' ');
            }
            if self.color {
                let _ = write!(
                    self.fields,
                    "\x1b[36m{}\x1b[0m=\"\x1b[32m{}\x1b[0m\"",
                    field.name(),
                    value
                );
            } else {
                let _ = write!(self.fields, "{}=\"{}\"", field.name(), value);
            }
        }
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        use std::fmt::Write;

        if !Self::should_skip_field(field.name()) {
            if !self.fields.is_empty() {
                self.fields.push(' ');
            }
            if self.color {
                let _ = write!(
                    self.fields,
                    "\x1b[36m{}\x1b[0m=\x1b[33m{}\x1b[0m",
                    field.name(),
                    value
                );
            } else {
                let _ = write!(self.fields, "{}={}", field.name(), value);
            }
        }
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        use std::fmt::Write;

        if !Self::should_skip_field(field.name()) {
            if !self.fields.is_empty() {
                self.fields.push(' ');
            }
            if self.color {
                let _ = write!(
                    self.fields,
                    "\x1b[36m{}\x1b[0m=\x1b[33m{}\x1b[0m",
                    field.name(),
                    value
                );
            } else {
                let _ = write!(self.fields, "{}={}", field.name(), value);
            }
        }
    }

    fn record_f64(&mut self, field: &Field, value: f64) {
        use std::fmt::Write;

        if !Self::should_skip_field(field.name()) {
            if !self.fields.is_empty() {
                self.fields.push(' ');
            }
            if self.color {
                let _ = write!(
                    self.fields,
                    "\x1b[36m{}\x1b[0m=\x1b[33m{:.2}\x1b[0m",
                    field.name(),
                    value
                );
            } else {
                let _ = write!(self.fields, "{}={:.2}", field.name(), value);
            }
        }
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        use std::fmt::Write;

        if !Self::should_skip_field(field.name()) {
            if !self.fields.is_empty() {
                self.fields.push(' ');
            }
            if self.color {
                let color = if value { "32" } else { "31" }; // green/red
                let _ = write!(
                    self.fields,
                    "\x1b[36m{}\x1b[0m=\x1b[{}m{}\x1b[0m",
                    field.name(),
                    color,
                    value
                );
            } else {
                let _ = write!(self.fields, "{}={}", field.name(), value);
            }
        }
    }

    fn record_error(&mut self, field: &Field, value: &(dyn std::error::Error + 'static)) {
        use std::fmt::Write;

        if !Self::should_skip_field(field.name()) {
            if !self.fields.is_empty() {
                self.fields.push(' ');
            }
            if self.color {
                let _ = write!(
                    self.fields,
                    "\x1b[36m{}\x1b[0m=\"\x1b[31;1m{}\x1b[0m\"",
                    field.name(),
                    value
                );
            } else {
                let _ = write!(self.fields, "{}=\"{}\"", field.name(), value);
            }
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════════════
// Context Field Extraction
// ═══════════════════════════════════════════════════════════════════════════════

/// Storage for recorded span fields, used for context extraction
///
/// Stored in span extensions to allow walking up ancestry and finding field values.
#[derive(Default)]
struct RecordedFields {
    fields: std::collections::HashMap<String, String>,
}

impl RecordedFields {
    fn new() -> Self {
        Self::default()
    }

    fn get(&self, name: &str) -> Option<&String> {
        self.fields.get(name)
    }
}

impl Visit for RecordedFields {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        self.fields
            .insert(field.name().to_string(), format!("{:?}", value));
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        self.fields
            .insert(field.name().to_string(), value.to_string());
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        self.fields
            .insert(field.name().to_string(), value.to_string());
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        self.fields
            .insert(field.name().to_string(), value.to_string());
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        self.fields
            .insert(field.name().to_string(), value.to_string());
    }
}

/// Visitor that extracts a single named field's value
struct ContextFieldVisitor<'a> {
    target_field: &'a str,
    value: Option<String>,
}

impl<'a> ContextFieldVisitor<'a> {
    fn new(target_field: &'a str) -> Self {
        Self {
            target_field,
            value: None,
        }
    }
}

impl<'a> Visit for ContextFieldVisitor<'a> {
    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        if field.name() == self.target_field {
            self.value = Some(format!("{:?}", value));
        }
    }

    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == self.target_field {
            self.value = Some(value.to_string());
        }
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        if field.name() == self.target_field {
            self.value = Some(value.to_string());
        }
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        if field.name() == self.target_field {
            self.value = Some(value.to_string());
        }
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        if field.name() == self.target_field {
            self.value = Some(value.to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_vtr_kind_boundary() {
        assert_eq!(extract_vtr_kind("myapp::vtr", "┃ kitty::ls"), "boundary");
        assert_eq!(extract_vtr_kind("vtr", "┃ kitty::ls args=5"), "boundary");
    }

    #[test]
    fn test_extract_vtr_kind_effect() {
        assert_eq!(extract_vtr_kind("vtr", "! io::write path=/tmp"), "effect");
    }

    #[test]
    fn test_extract_vtr_kind_markers_without_vtr_target() {
        assert_eq!(extract_vtr_kind("myapp", "┃ boundary"), "boundary");
        assert_eq!(extract_vtr_kind("myapp", "● checkpoint"), "checkpoint");
        assert_eq!(extract_vtr_kind("myapp", "◆ state change"), "state");
    }

    #[test]
    fn test_extract_vtr_kind_no_marker() {
        assert_eq!(extract_vtr_kind("myapp", "just a normal message"), "");
    }

    #[test]
    fn test_compaction_key_equality() {
        let key1 = CompactionKey {
            file: "src/main.rs".to_string(),
            line: 42,
            vtr_kind: "boundary".to_string(),
        };
        let key2 = CompactionKey {
            file: "src/main.rs".to_string(),
            line: 42,
            vtr_kind: "boundary".to_string(),
        };
        let key3 = CompactionKey {
            file: "src/main.rs".to_string(),
            line: 43, // Different line
            vtr_kind: "boundary".to_string(),
        };

        assert_eq!(key1, key2);
        assert_ne!(key1, key3);
    }
}
