//! Compacting journald layer - consolidates consecutive duplicate log entries
//!
//! When the same log statement fires rapidly (e.g., in a polling loop), this layer
//! collapses them into a single entry with a count suffix:
//!
//! ```text
//! // Instead of:
//! DEBUG kitty::get-text socket="..."
//! DEBUG kitty::get-text socket="..."
//! DEBUG kitty::get-text socket="..."
//!
//! // You see:
//! DEBUG kitty::get-text socket="..." ×3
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
//! ## Flush Triggers
//!
//! The pending entry is flushed when:
//! - A different compaction key arrives
//! - 100ms passes since the first event in the group (prevents stale buffering)
//! - `flush()` is called explicitly
//!
//! ## Thread Safety
//!
//! The buffer is protected by a mutex. In high-throughput scenarios, consider
//! using the non-compacting `JournaldLayer` to avoid lock contention.

use std::fmt::Write as FmtWrite;
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tracing::field::{Field, Visit};
use tracing::{Event, Level, Subscriber};
use tracing_subscriber::layer::Context;
use tracing_subscriber::registry::LookupSpan;
use tracing_subscriber::Layer;

/// Global sequence counter for VTR_SEQ field
///
/// Increments for every event emitted, providing O(1) line numbers relative
/// to process start. spacejn uses this to display line numbers without
/// needing to iterate the entire journal.
///
/// Starts at 1 (first event = line 1).
static VTR_SEQ: AtomicU64 = AtomicU64::new(1);

/// Maximum time to hold a pending entry before auto-flushing (100ms)
/// This prevents log entries from appearing "late" in journald
const FLUSH_TIMEOUT: Duration = Duration::from_millis(100);

/// Compacting journald layer that consolidates consecutive duplicate log entries.
///
/// Entries with the same (file, line, vtr_kind) compaction key are collapsed
/// and emitted with a `×N` suffix showing the repetition count.
///
/// # Example
///
/// ```rust,ignore
/// use vtr::trace::CompactingJournaldLayer;
/// use tracing_subscriber::prelude::*;
///
/// let compacting = CompactingJournaldLayer::new()?
///     .with_syslog_identifier("myapp".to_string());
///
/// tracing_subscriber::registry()
///     .with(compacting)
///     .init();
/// ```
pub struct CompactingJournaldLayer {
    syslog_identifier: String,
    buffer: Mutex<CompactionBuffer>,
}

/// Internal buffer state for compaction
struct CompactionBuffer {
    pending: Option<PendingEntry>,
    // last_flush tracked implicitly via pending.first_seen
}

/// A buffered entry waiting to be flushed
struct PendingEntry {
    /// Compaction key: (file, line, vtr_kind)
    key: CompactionKey,
    /// The formatted message (without count suffix)
    message: String,
    /// Log level for priority
    level: Level,
    /// Target (module path)
    target: String,
    /// How many times this entry has been seen
    count: u32,
    /// When this group started (for timeout flush)
    first_seen: Instant,
    /// VTR span depth (computed from span ancestry)
    vtr_depth: u32,
    /// VTR span chain (colon-separated span names)
    vtr_span_id: String,
    /// VTR structural hash for pattern detection
    vtr_structural_hash: String,
    /// VTR sequence number (monotonic counter since process start).
    /// First event in a compaction group gets this sequence number.
    /// For compacted entries, this is the sequence of the first occurrence.
    vtr_seq: u64,
}

/// Key for determining if two entries should be compacted together
#[derive(PartialEq, Eq, Clone, Debug)]
struct CompactionKey {
    file: String,
    line: u32,
    vtr_kind: String,
}

impl CompactingJournaldLayer {
    /// Create a new compacting journald layer
    ///
    /// # Errors
    /// Returns an error if the journald socket doesn't exist
    pub fn new() -> std::io::Result<Self> {
        let socket_path = std::path::Path::new("/run/systemd/journal/socket");
        if !socket_path.exists() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "journald socket not found at /run/systemd/journal/socket",
            ));
        }
        Ok(Self {
            syslog_identifier: String::new(),
            buffer: Mutex::new(CompactionBuffer { pending: None }),
        })
    }

    /// Set the SYSLOG_IDENTIFIER field for journald
    pub fn with_syslog_identifier(mut self, identifier: String) -> Self {
        self.syslog_identifier = identifier;
        self
    }

    /// Flush any pending entry to journald
    ///
    /// Call this before shutdown to ensure no logs are lost
    pub fn flush(&self) {
        let mut buffer = self.buffer.lock().unwrap();
        if let Some(pending) = buffer.pending.take() {
            self.emit_entry(&pending);
        }
    }

    /// Emit a pending entry to journald
    fn emit_entry(&self, entry: &PendingEntry) {
        let message = if entry.count > 1 {
            format!("{} ×{}", entry.message, entry.count)
        } else {
            entry.message.clone()
        };

        let mut fields: Vec<(&str, String)> = vec![("TARGET", entry.target.clone())];

        if !self.syslog_identifier.is_empty() {
            fields.push(("SYSLOG_IDENTIFIER", self.syslog_identifier.clone()));
        }

        fields.push(("CODE_FILE", entry.key.file.clone()));
        fields.push(("CODE_LINE", entry.key.line.to_string()));

        // Add VTR_KIND if present (helps with log filtering)
        if !entry.key.vtr_kind.is_empty() {
            fields.push(("VTR_KIND", entry.key.vtr_kind.clone()));
        }

        // Add REPEAT_COUNT for entries that were compacted (for programmatic access)
        if entry.count > 1 {
            fields.push(("REPEAT_COUNT", entry.count.to_string()));
        }

        // VTR structured fields for view-time collapse
        // These enable spacejn to reconstruct span trees and apply pattern detection
        fields.push(("VTR_DEPTH", entry.vtr_depth.to_string()));

        if !entry.vtr_span_id.is_empty() {
            fields.push(("VTR_SPAN_ID", entry.vtr_span_id.clone()));
        }

        if !entry.vtr_structural_hash.is_empty() {
            fields.push(("VTR_STRUCTURAL_HASH", entry.vtr_structural_hash.clone()));
        }

        // VTR_SEQ: Monotonic sequence number for O(1) line number lookup
        // spacejn uses this to display line numbers relative to process start
        // without iterating the entire journal
        fields.push(("VTR_SEQ", entry.vtr_seq.to_string()));

        let field_refs: Vec<(&str, &str)> =
            fields.iter().map(|(k, v)| (*k, v.as_str())).collect();

        let _ = libsystemd::logging::journal_send(
            level_to_priority(entry.level),
            &message,
            field_refs.into_iter(),
        );
    }
}

impl Default for CompactingJournaldLayer {
    fn default() -> Self {
        Self::new().expect("Failed to connect to journald")
    }
}

impl Drop for CompactingJournaldLayer {
    fn drop(&mut self) {
        // Flush any pending entry on shutdown
        self.flush();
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

/// Extract VTR kind from event metadata
///
/// Checks in order:
/// 1. Target contains "vtr" -> extract semantic marker from message prefix
/// 2. Message starts with VTR marker (┃ ! ● ◆ ? → ✗) -> use marker
/// 3. Empty string (no VTR kind)
fn extract_vtr_kind(target: &str, message: &str) -> String {
    // VTR markers and their meanings (from vtr.rs documentation)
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
    // (some code may use markers directly)
    for (marker, kind) in VTR_MARKERS {
        if message.trim_start().starts_with(marker) {
            return kind.to_string();
        }
    }

    String::new()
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

    fn into_formatted(self, level: Level) -> String {
        let base = if self.fields.is_empty() {
            self.message
        } else {
            format!("{} {}", self.message, self.fields)
        };
        format!("{} {}", level_to_str(level), base)
    }

    fn raw_message(&self) -> &str {
        &self.message
    }
}

impl Visit for MessageVisitor {
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "message" {
            self.message = value.to_string();
        } else {
            if !self.fields.is_empty() {
                self.fields.push(' ');
            }
            let _ = write!(self.fields, "{}=\"{}\"", field.name(), value);
        }
    }

    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        if field.name() == "message" {
            self.message = format!("{:?}", value);
        } else {
            if !self.fields.is_empty() {
                self.fields.push(' ');
            }
            let _ = write!(self.fields, "{}={:?}", field.name(), value);
        }
    }

    fn record_i64(&mut self, field: &Field, value: i64) {
        if !self.fields.is_empty() {
            self.fields.push(' ');
        }
        let _ = write!(self.fields, "{}={}", field.name(), value);
    }

    fn record_u64(&mut self, field: &Field, value: u64) {
        if !self.fields.is_empty() {
            self.fields.push(' ');
        }
        let _ = write!(self.fields, "{}={}", field.name(), value);
    }

    fn record_f64(&mut self, field: &Field, value: f64) {
        if !self.fields.is_empty() {
            self.fields.push(' ');
        }
        let _ = write!(self.fields, "{}={:.2}", field.name(), value);
    }

    fn record_bool(&mut self, field: &Field, value: bool) {
        if !self.fields.is_empty() {
            self.fields.push(' ');
        }
        let _ = write!(self.fields, "{}={}", field.name(), value);
    }

    fn record_error(&mut self, field: &Field, value: &(dyn std::error::Error + 'static)) {
        if !self.fields.is_empty() {
            self.fields.push(' ');
        }
        let _ = write!(self.fields, "{}=\"{}\"", field.name(), value);
    }
}

/// Compute structural hash for pattern detection
///
/// The hash is based on: span chain + vtr_kind + file:line
/// This enables spacejn to detect repeated blocks with same structure
fn compute_structural_hash(span_chain: &str, vtr_kind: &str, file: &str, line: u32) -> String {
    use std::collections::hash_map::DefaultHasher;
    let mut hasher = DefaultHasher::new();
    span_chain.hash(&mut hasher);
    vtr_kind.hash(&mut hasher);
    file.hash(&mut hasher);
    line.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

impl<S> Layer<S> for CompactingJournaldLayer
where
    S: Subscriber + for<'a> LookupSpan<'a>,
{
    // NOTE: on_enter/on_exit are NOT implemented here intentionally.
    //
    // VTR semantic tracing uses EVENT markers (→ ← ● ◆ ! etc.) emitted via
    // tracing macros (state!, boundary!, checkpoint!, scope!), not span lifecycle.
    //
    // Emitting enter/exit for every #[instrument] span creates massive noise
    // (thousands of function call boundaries per second). The collapse algorithm
    // works on event markers, which are emitted explicitly at semantic boundaries.
    //
    // If span-level enter/exit is needed in the future, filter to only emit for
    // spans with "vtr" in the target or a vtr_scope field.

    fn on_event(&self, event: &Event<'_>, ctx: Context<'_, S>) {
        let level = *event.metadata().level();
        let target = event.metadata().target();

        // Extract file/line for compaction key
        let file = event
            .metadata()
            .file()
            .unwrap_or("unknown")
            .to_string();
        let line = event.metadata().line().unwrap_or(0);

        // Collect message and fields
        let mut visitor = MessageVisitor::new();
        event.record(&mut visitor);

        // Extract VTR kind for compaction key
        let vtr_kind = extract_vtr_kind(target, visitor.raw_message());

        // Extract VTR fields from span context
        // Depth = number of spans in the current scope
        // Span chain = colon-separated span names (root:child:grandchild)
        let (vtr_depth, vtr_span_id) = ctx
            .event_scope(event)
            .map(|scope| {
                let span_names: Vec<&str> = scope.from_root().map(|span| span.name()).collect();
                let depth = span_names.len() as u32;
                let chain = span_names.join(":");
                (depth, chain)
            })
            .unwrap_or((0, String::new()));

        // Compute structural hash for pattern detection
        let vtr_structural_hash = compute_structural_hash(&vtr_span_id, &vtr_kind, &file, line);

        let key = CompactionKey {
            file: file.clone(),
            line,
            vtr_kind: vtr_kind.clone(),
        };
        let formatted = visitor.into_formatted(level);

        let mut buffer = self.buffer.lock().unwrap();

        // Check if we have a pending entry
        if let Some(ref mut pending) = buffer.pending {
            // Check timeout first - if expired, flush regardless of key match
            if pending.first_seen.elapsed() >= FLUSH_TIMEOUT {
                let old_pending = buffer.pending.take().unwrap();
                self.emit_entry(&old_pending);
                // Start new pending with fresh sequence number
                let seq = VTR_SEQ.fetch_add(1, Ordering::Relaxed);
                buffer.pending = Some(PendingEntry {
                    key,
                    message: formatted,
                    level,
                    target: target.to_string(),
                    count: 1,
                    first_seen: Instant::now(),
                    vtr_depth,
                    vtr_span_id,
                    vtr_structural_hash,
                    vtr_seq: seq,
                });
                return;
            }

            // Check if key matches
            if pending.key == key {
                // Same key - increment count
                pending.count += 1;
                return;
            } else {
                // Different key - flush pending and start new
                let old_pending = buffer.pending.take().unwrap();
                self.emit_entry(&old_pending);
            }
        }

        // Start new pending entry with fresh sequence number
        let seq = VTR_SEQ.fetch_add(1, Ordering::Relaxed);
        buffer.pending = Some(PendingEntry {
            key,
            message: formatted,
            level,
            target: target.to_string(),
            count: 1,
            first_seen: Instant::now(),
            vtr_depth,
            vtr_span_id,
            vtr_structural_hash,
            vtr_seq: seq,
        });
    }
}
