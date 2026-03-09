//! Basic journald layer with level prefix in message
//!
//! The standard tracing-journald layer sends the level as PRIORITY field,
//! but journalctl's short format doesn't display it. This layer includes
//! a human-readable level prefix in the MESSAGE field itself:
//!
//! ```text
//! DEBUG Pane(k5)::Pulse { 0.31, token ws:4 }
//! INFO  Connected to socket
//! WARN  Slow response detected
//! ```
//!
//! # VTR Internal Field Filtering
//!
//! VTR semantic macros (boundary!, state!, effect!, etc.) emit internal fields
//! that duplicate information already present in the message. This layer filters
//! them to avoid noise in journald output.

use std::fmt::Write as FmtWrite;
use tracing::field::{Field, Visit};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::layer::Context;
use tracing_subscriber::registry::LookupSpan;
use tracing_subscriber::Layer;

/// VTR internal fields to filter from output.
/// These are emitted by semantic macros (boundary!, state!, effect!, etc.)
/// but duplicate information already present in the message itself.
///
/// This mirrors the filter list in vtr::trace::format to ensure consistent
/// output between VtrFormat (stderr) and JournaldLayer (journald).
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

/// Journald layer that prefixes messages with log level
///
/// Unlike tracing-journald which only sets PRIORITY, this layer includes
/// the level in the MESSAGE field so it's visible in `journalctl` output.
///
/// # Example
///
/// ```rust,ignore
/// use vtr::trace::JournaldLayer;
/// use tracing_subscriber::prelude::*;
///
/// let journald = JournaldLayer::new()?
///     .with_syslog_identifier("myapp".to_string());
///
/// tracing_subscriber::registry()
///     .with(journald)
///     .init();
/// ```
pub struct JournaldLayer {
    syslog_identifier: String,
}

impl JournaldLayer {
    /// Create a new journald layer
    ///
    /// # Errors
    /// Returns an error if the journald socket doesn't exist
    pub fn new() -> std::io::Result<Self> {
        // Verify journald is available by checking the socket exists
        // (don't send a test message - that clutters logs)
        let socket_path = std::path::Path::new("/run/systemd/journal/socket");
        if !socket_path.exists() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "journald socket not found at /run/systemd/journal/socket",
            ));
        }
        Ok(Self {
            syslog_identifier: String::new(),
        })
    }

    /// Set the SYSLOG_IDENTIFIER field for journald
    ///
    /// This appears in journalctl output and can be used for filtering:
    /// ```bash
    /// journalctl -t myapp
    /// ```
    pub fn with_syslog_identifier(mut self, identifier: String) -> Self {
        self.syslog_identifier = identifier;
        self
    }
}

impl Default for JournaldLayer {
    fn default() -> Self {
        Self::new().expect("Failed to connect to journald")
    }
}

/// Convert tracing Level to systemd Priority
fn level_to_priority(level: Level) -> libsystemd::logging::Priority {
    match level {
        Level::ERROR => libsystemd::logging::Priority::Error,
        Level::WARN => libsystemd::logging::Priority::Warning,
        Level::INFO => libsystemd::logging::Priority::Info,
        Level::DEBUG => libsystemd::logging::Priority::Debug,
        Level::TRACE => libsystemd::logging::Priority::Debug,
    }
}

/// Convert tracing Level to display string (fixed width for alignment)
fn level_to_str(level: Level) -> &'static str {
    match level {
        Level::ERROR => "ERROR",
        Level::WARN => "WARN ",
        Level::INFO => "INFO ",
        Level::DEBUG => "DEBUG",
        Level::TRACE => "TRACE",
    }
}

/// Visitor that collects message and fields into a string
struct MessageVisitor {
    message: String,
    fields: String,
}

impl MessageVisitor {
    fn new() -> Self {
        Self {
            message: String::new(),
            fields: String::new(),
        }
    }

    fn into_formatted(self) -> String {
        if self.fields.is_empty() {
            self.message
        } else {
            format!("{} {}", self.message, self.fields)
        }
    }
}

impl Visit for MessageVisitor {
    fn record_str(&mut self, field: &Field, value: &str) {
        let name = field.name();
        if name == "message" {
            self.message = value.to_string();
        } else if !is_vtr_internal_field(name) {
            // Skip VTR internal fields - they duplicate info already in the message
            if !self.fields.is_empty() {
                self.fields.push(' ');
            }
            let _ = write!(self.fields, "{}=\"{}\"", name, value);
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        let name = field.name();
        if name == "message" {
            self.message = format!("{:?}", value);
        } else if !is_vtr_internal_field(name) {
            if !self.fields.is_empty() {
                self.fields.push(' ');
            }
            let _ = write!(self.fields, "{}={:?}", name, value);
        }
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        let name = field.name();
        if is_vtr_internal_field(name) {
            return;
        }
        if !self.fields.is_empty() {
            self.fields.push(' ');
        }
        let _ = write!(self.fields, "{}={}", name, value);
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        let name = field.name();
        if is_vtr_internal_field(name) {
            return;
        }
        if !self.fields.is_empty() {
            self.fields.push(' ');
        }
        let _ = write!(self.fields, "{}={}", name, value);
    }

    fn record_f64(&mut self, field: &Field, value: f64) {
        let name = field.name();
        if is_vtr_internal_field(name) {
            return;
        }
        if !self.fields.is_empty() {
            self.fields.push(' ');
        }
        let _ = write!(self.fields, "{}={:.2}", name, value);
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        let name = field.name();
        if is_vtr_internal_field(name) {
            return;
        }
        if !self.fields.is_empty() {
            self.fields.push(' ');
        }
        let _ = write!(self.fields, "{}={}", name, value);
    }

    fn record_error(&mut self, field: &Field, value: &(dyn std::error::Error + 'static)) {
        let name = field.name();
        if is_vtr_internal_field(name) {
            return;
        }
        if !self.fields.is_empty() {
            self.fields.push(' ');
        }
        let _ = write!(self.fields, "{}=\"{}\"", name, value);
    }
}

impl<S> Layer<S> for JournaldLayer
where
    S: Subscriber + for<'a> LookupSpan<'a>,
{
    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        let level = *event.metadata().level();
        let target = event.metadata().target();

        // Collect message and fields
        let mut visitor = MessageVisitor::new();
        event.record(&mut visitor);
        let formatted = visitor.into_formatted();

        // Build message with level prefix
        // Format: "LEVEL message fields..."
        let message = format!("{} {}", level_to_str(level), formatted);

        // Build extra fields for journald
        let mut fields: Vec<(&str, String)> = vec![("TARGET", target.to_string())];

        if !self.syslog_identifier.is_empty() {
            fields.push(("SYSLOG_IDENTIFIER", self.syslog_identifier.clone()));
        }

        // Add code location if available
        if let Some(file) = event.metadata().file() {
            fields.push(("CODE_FILE", file.to_string()));
        }
        if let Some(line) = event.metadata().line() {
            fields.push(("CODE_LINE", line.to_string()));
        }

        // Send to journald
        let field_refs: Vec<(&str, &str)> =
            fields.iter().map(|(k, v)| (*k, v.as_str())).collect();

        let _ = libsystemd::logging::journal_send(
            level_to_priority(level),
            &message,
            field_refs.into_iter(),
        );
    }
}
