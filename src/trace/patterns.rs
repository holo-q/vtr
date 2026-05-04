//! Block-Wide Collapse Pattern Detection
//!
//! Folds repeated span-aligned blocks in trace output. Instead of showing:
//!
//! ```text
//! → poll_background trace_id=abc123
//!   ● phase_4 needs=0
//! ← poll_background
//! → poll_background trace_id=def456
//!   ● phase_4 needs=0
//! ← poll_background
//! ... (×28 more)
//! ```
//!
//! We collapse to:
//!
//! ```text
//! → poll_background trace_id=abc123
//!   ● phase_4 needs=0
//! ← poll_background
//! [×29 more, Δtrace_id]
//! ```
//!
//! ## Algorithm
//!
//! 1. **Parse span tree**: Extract span blocks from raw events (enter → content → exit)
//! 2. **Recursive collapse**: Inner spans collapse first, then outer spans
//! 3. **Structural hash**: Group consecutive blocks by structure (ignoring values)
//! 4. **Delta computation**: Track which field values changed across repetitions
//!
//! ## Performance
//!
//! Pattern detection is **retrospective only** - runs when draining the ring buffer,
//! not on the hot path. Uses rayon for parallel processing and fxhash for fast hashing.

use std::collections::HashSet;
use std::fmt;
use std::hash::{Hash, Hasher};

use fxhash::FxHasher;
use rayon::prelude::*;

use super::kind::TraceKind;
use super::layer::TraceSnapshot;

// ═══════════════════════════════════════════════════════════════════════════════
// Core Types
// ═══════════════════════════════════════════════════════════════════════════════

/// A span-aligned block: enter event + inner content + exit event
///
/// Inner content is ALREADY collapsed recursively - can contain nested blocks,
/// single events, or collapse indicators.
#[derive(Debug, Clone)]
pub struct SpanBlock {
    /// The span enter event (→)
    pub enter: TraceSnapshot,
    /// Inner content - already collapsed recursively
    pub inner: Vec<CollapsedOutput>,
    /// The span exit event (←), if present (may be missing if span is still open)
    pub exit: Option<TraceSnapshot>,
}

/// Output after pattern collapse
#[derive(Debug, Clone)]
pub enum CollapsedOutput {
    /// Single event, not part of a collapsed block
    Single(TraceSnapshot),
    /// A span block shown in full (first occurrence of a repeated pattern)
    Block(SpanBlock),
    /// Collapse indicator following a block - shows how many more repetitions
    Collapsed {
        /// Number of additional repetitions (not counting the first)
        count: u32,
        /// Field names that changed across repetitions (delta indicator)
        deltas: Vec<String>,
    },
}

/// A field that changed between block repetitions
#[derive(Debug, Clone)]
pub struct FieldDelta {
    /// Field name
    pub field: String,
    /// Whether this field changed
    pub changed: bool,
}

// ═══════════════════════════════════════════════════════════════════════════════
// Internal Types for Parsing
// ═══════════════════════════════════════════════════════════════════════════════

/// Raw span during parsing (before recursive collapse)
struct RawSpan {
    enter: TraceSnapshot,
    inner_events: Vec<TraceSnapshot>,
    exit: Option<TraceSnapshot>,
}

/// Builder for raw spans
struct RawSpanBuilder {
    enter: TraceSnapshot,
    inner_events: Vec<TraceSnapshot>,
    exit: Option<TraceSnapshot>,
}

impl RawSpanBuilder {
    fn new(enter: TraceSnapshot) -> Self {
        Self {
            enter,
            inner_events: Vec::new(),
            exit: None,
        }
    }

    fn build(self) -> RawSpan {
        RawSpan {
            enter: self.enter,
            inner_events: self.inner_events,
            exit: self.exit,
        }
    }
}

/// Group of consecutive blocks with same structural hash
struct BlockGroup {
    #[allow(dead_code)]
    hash: u64,
    blocks: Vec<SpanBlock>,
}

// ═══════════════════════════════════════════════════════════════════════════════
// Structural Hashing
// ═══════════════════════════════════════════════════════════════════════════════

impl SpanBlock {
    /// Compute structural hash - ignores field VALUES, only structure
    ///
    /// Two blocks with the same code locations, event types, and field names
    /// (but different field values) will have the same structural hash.
    pub fn structural_hash(&self) -> u64 {
        let mut hasher = FxHasher::default();

        // Hash enter location + field NAMES (not values)
        hash_event_structure(&self.enter, &mut hasher);

        // Hash inner content structure
        for item in &self.inner {
            hash_collapsed_structure(item, &mut hasher);
        }

        // Hash exit if present
        if let Some(ref exit) = self.exit {
            hash_event_structure(exit, &mut hasher);
        }

        hasher.finish()
    }

    /// Compute delta between this block and another with same structure
    ///
    /// Returns list of field names that have different values.
    pub fn compute_delta(&self, other: &SpanBlock) -> Vec<FieldDelta> {
        let mut deltas = Vec::new();

        // Compare enter event fields
        for (name, value) in &self.enter.fields {
            if let Some((_, other_value)) = other.enter.fields.iter().find(|(n, _)| n == name) {
                if value != other_value {
                    deltas.push(FieldDelta {
                        field: name.clone(),
                        changed: true,
                    });
                }
            }
        }

        // Could also compare inner content and exit, but enter fields
        // typically contain the varying values (trace_id, etc.)

        deltas
    }
}

/// Hash the structure of an event (location + field names, not values)
fn hash_event_structure<H: Hasher>(event: &TraceSnapshot, hasher: &mut H) {
    event.file.hash(hasher);
    event.line.hash(hasher);
    event.kind.hash(hasher);
    event.target.hash(hasher);
    event.name.hash(hasher);

    // Hash field NAMES only, not values
    for (name, _) in &event.fields {
        name.hash(hasher);
    }
}

/// Hash the structure of a collapsed output item
fn hash_collapsed_structure<H: Hasher>(item: &CollapsedOutput, hasher: &mut H) {
    match item {
        CollapsedOutput::Single(event) => {
            0u8.hash(hasher); // Discriminant
            hash_event_structure(event, hasher);
        }
        CollapsedOutput::Block(block) => {
            1u8.hash(hasher); // Discriminant
                              // Recursively hash block structure
            block.structural_hash().hash(hasher);
        }
        CollapsedOutput::Collapsed { count: _, deltas } => {
            2u8.hash(hasher); // Discriminant
                              // Delta field names are part of structure
            for delta in deltas {
                delta.hash(hasher);
            }
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════════════
// Main Algorithm: Recursive Collapse
// ═══════════════════════════════════════════════════════════════════════════════

/// Main entry point: recursively collapse a stream of events
///
/// # Algorithm
///
/// 1. Parse events into span tree (preserving nesting)
/// 2. Recursively collapse each span's inner content
/// 3. Group consecutive same-structure spans
/// 4. Emit first block + collapse indicator for repetitions
///
/// # Performance
///
/// Uses rayon for parallel processing of independent spans.
pub fn collapse_recursive(events: &[TraceSnapshot]) -> Vec<CollapsedOutput> {
    if events.is_empty() {
        return Vec::new();
    }

    // Step 1: Parse into spans (preserving nesting) + orphan events
    let (spans, orphans) = parse_span_tree(events);

    // Step 2: Recursively collapse each span's inner content (parallel)
    let collapsed_spans: Vec<SpanBlock> = spans
        .into_par_iter()
        .map(|span| SpanBlock {
            enter: span.enter,
            inner: collapse_recursive(&span.inner_events), // RECURSE
            exit: span.exit,
        })
        .collect();

    // Step 3: Group consecutive same-structure spans
    let grouped = group_by_structure(collapsed_spans);

    // Step 4: Collapse groups and compute deltas (parallel)
    let mut result = collapse_groups(grouped);

    // Step 5: Append orphan events (events outside any span)
    // These don't get collapsed since they're not part of spans
    result.extend(orphans.into_iter().map(CollapsedOutput::Single));

    result
}

/// Parse events into a tree of spans
///
/// Returns (spans at this level, orphan events outside any span)
fn parse_span_tree(events: &[TraceSnapshot]) -> (Vec<RawSpan>, Vec<TraceSnapshot>) {
    let mut spans = Vec::new();
    let mut orphans = Vec::new();
    let mut stack: Vec<RawSpanBuilder> = Vec::new();

    for event in events {
        match event.kind {
            TraceKind::Enter => {
                stack.push(RawSpanBuilder::new(event.clone()));
            }
            TraceKind::Exit => {
                if let Some(mut builder) = stack.pop() {
                    builder.exit = Some(event.clone());
                    let span = builder.build();

                    // If there's a parent span, add completed span as child events
                    if let Some(parent) = stack.last_mut() {
                        // Flatten span back into events for parent to see
                        parent.inner_events.push(span.enter);
                        parent.inner_events.extend(span.inner_events);
                        if let Some(exit) = span.exit {
                            parent.inner_events.push(exit);
                        }
                    } else {
                        // Top-level span
                        spans.push(span);
                    }
                } else {
                    // Exit without matching enter - treat as orphan
                    orphans.push(event.clone());
                }
            }
            _ => {
                // Non-span event
                if let Some(builder) = stack.last_mut() {
                    builder.inner_events.push(event.clone());
                } else {
                    orphans.push(event.clone());
                }
            }
        }
    }

    // Handle unclosed spans (still in progress)
    for builder in stack {
        spans.push(builder.build());
    }

    (spans, orphans)
}

/// Group consecutive blocks by structural hash
///
/// Returns groups of blocks where each group has the same structure.
/// Non-consecutive blocks with the same structure form separate groups.
fn group_by_structure(blocks: Vec<SpanBlock>) -> Vec<BlockGroup> {
    if blocks.is_empty() {
        return Vec::new();
    }

    // Compute structural hash for each block (parallel for large inputs)
    let hashed: Vec<(u64, SpanBlock)> = if blocks.len() > 100 {
        blocks
            .into_par_iter()
            .map(|b| (b.structural_hash(), b))
            .collect()
    } else {
        blocks
            .into_iter()
            .map(|b| (b.structural_hash(), b))
            .collect()
    };

    // Group consecutive runs with same hash
    let mut groups = Vec::new();
    let mut current_hash: Option<u64> = None;
    let mut current_blocks: Vec<SpanBlock> = Vec::new();

    for (hash, block) in hashed {
        if Some(hash) == current_hash {
            current_blocks.push(block);
        } else {
            if !current_blocks.is_empty() {
                groups.push(BlockGroup {
                    hash: current_hash.unwrap(),
                    blocks: std::mem::take(&mut current_blocks),
                });
            }
            current_hash = Some(hash);
            current_blocks.push(block);
        }
    }

    if !current_blocks.is_empty() {
        groups.push(BlockGroup {
            hash: current_hash.unwrap(),
            blocks: current_blocks,
        });
    }

    groups
}

/// Collapse groups into output, computing deltas
fn collapse_groups(groups: Vec<BlockGroup>) -> Vec<CollapsedOutput> {
    // Process groups - parallel for large inputs
    let process_group = |group: BlockGroup| -> Vec<CollapsedOutput> {
        if group.blocks.len() == 1 {
            // No repetition, emit as-is
            vec![CollapsedOutput::Block(
                group.blocks.into_iter().next().unwrap(),
            )]
        } else {
            // Multiple repetitions: emit first + collapse indicator
            let first = group.blocks[0].clone();
            let count = (group.blocks.len() - 1) as u32;

            // Compute which fields changed across repetitions
            let deltas: Vec<String> = group.blocks[1..]
                .iter()
                .flat_map(|b| first.compute_delta(b))
                .filter(|d| d.changed)
                .map(|d| d.field)
                .collect::<HashSet<_>>()
                .into_iter()
                .collect();

            vec![
                CollapsedOutput::Block(first),
                CollapsedOutput::Collapsed { count, deltas },
            ]
        }
    };

    if groups.len() > 10 {
        groups.into_par_iter().flat_map(process_group).collect()
    } else {
        groups.into_iter().flat_map(process_group).collect()
    }
}

// ═══════════════════════════════════════════════════════════════════════════════
// Display Formatting
// ═══════════════════════════════════════════════════════════════════════════════

impl fmt::Display for CollapsedOutput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CollapsedOutput::Single(event) => {
                write!(f, "{}", format_event(event))
            }
            CollapsedOutput::Block(block) => {
                // Format enter event
                writeln!(f, "{}", format_event(&block.enter))?;

                // Format inner content (indented)
                for item in &block.inner {
                    for line in item.to_string().lines() {
                        writeln!(f, "  {}", line)?;
                    }
                }

                // Format exit event if present
                if let Some(ref exit) = block.exit {
                    write!(f, "{}", format_event(exit))?;
                }

                Ok(())
            }
            CollapsedOutput::Collapsed { count, deltas } => {
                if deltas.is_empty() {
                    write!(f, "[×{} more]", count)
                } else {
                    write!(f, "[×{} more, Δ{}]", count, deltas.join(","))
                }
            }
        }
    }
}

/// Format a single event for display (simplified)
fn format_event(event: &TraceSnapshot) -> String {
    let marker = match event.kind {
        TraceKind::Enter => "→",
        TraceKind::Exit => "←",
        TraceKind::Checkpoint => "●",
        TraceKind::State => "◆",
        TraceKind::Decision => "?",
        TraceKind::Effect => "!",
        TraceKind::Boundary => "┃",
        TraceKind::Error => "✗",
        TraceKind::Event => "",
    };

    let fields_str: String = event
        .fields
        .iter()
        .map(|(k, v)| format!("{}={}", k, v))
        .collect::<Vec<_>>()
        .join(" ");

    if fields_str.is_empty() {
        format!("{} {}", marker, event.name)
    } else {
        format!("{} {} {}", marker, event.name, fields_str)
    }
}

// ═══════════════════════════════════════════════════════════════════════════════
// Colored Display (for stderr output)
// ═══════════════════════════════════════════════════════════════════════════════

impl CollapsedOutput {
    /// Format with ANSI colors for stderr display
    pub fn format_colored(&self, depth: u32) -> String {
        use nu_ansi_term::{Color, Style};

        let indent = "  ".repeat(depth as usize);

        match self {
            CollapsedOutput::Single(event) => {
                format!("{}{}", indent, format_event_colored(event))
            }
            CollapsedOutput::Block(block) => {
                let mut result = String::new();

                // Enter event
                result.push_str(&format!(
                    "{}{}\n",
                    indent,
                    format_event_colored(&block.enter)
                ));

                // Inner content (increased depth)
                for item in &block.inner {
                    result.push_str(&item.format_colored(depth + 1));
                    result.push('\n');
                }

                // Exit event
                if let Some(ref exit) = block.exit {
                    result.push_str(&format!("{}{}", indent, format_event_colored(exit)));
                }

                result
            }
            CollapsedOutput::Collapsed { count, deltas } => {
                let dim = Style::new().dimmed();
                let delta_style = Color::Yellow.bold();

                if deltas.is_empty() {
                    format!(
                        "{}{}[×{} more]{}",
                        indent,
                        dim.prefix(),
                        count,
                        dim.suffix()
                    )
                } else {
                    format!(
                        "{}{}[×{} more, {}Δ{}{}]{}",
                        indent,
                        dim.prefix(),
                        count,
                        delta_style.prefix(),
                        deltas.join(","),
                        delta_style.suffix(),
                        dim.suffix()
                    )
                }
            }
        }
    }
}

/// Format a single event with colors
fn format_event_colored(event: &TraceSnapshot) -> String {
    use nu_ansi_term::Color;

    let (marker, marker_color) = match event.kind {
        TraceKind::Enter => ("→", Color::Cyan),
        TraceKind::Exit => ("←", Color::Cyan),
        TraceKind::Checkpoint => ("●", Color::Green),
        TraceKind::State => ("◆", Color::Yellow),
        TraceKind::Decision => ("?", Color::Blue),
        TraceKind::Effect => ("!", Color::Red),
        TraceKind::Boundary => ("┃", Color::Magenta),
        TraceKind::Error => ("✗", Color::Red),
        TraceKind::Event => ("", Color::White),
    };

    let colored_marker = marker_color.paint(marker);

    let fields_str: String = event
        .fields
        .iter()
        .map(|(k, v)| {
            format!(
                "{}={}",
                Color::Cyan.paint(k.as_str()),
                Color::Green.paint(format!("\"{}\"", v))
            )
        })
        .collect::<Vec<_>>()
        .join(" ");

    if fields_str.is_empty() {
        format!("{} {}", colored_marker, event.name)
    } else {
        format!("{} {} {}", colored_marker, event.name, fields_str)
    }
}

// ═══════════════════════════════════════════════════════════════════════════════
// Tests
// ═══════════════════════════════════════════════════════════════════════════════

#[cfg(test)]
mod tests {
    use super::*;

    fn make_event(kind: TraceKind, name: &str, fields: Vec<(&str, &str)>) -> TraceSnapshot {
        TraceSnapshot {
            depth: 0,
            kind,
            target: "test".to_string(),
            name: name.to_string(),
            message: String::new(),
            fields: fields
                .into_iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
            file: Some("test.rs".to_string()),
            line: Some(1),
            trace_id: None,
        }
    }

    #[test]
    fn test_single_span_no_collapse() {
        let events = vec![
            make_event(TraceKind::Enter, "foo", vec![("id", "1")]),
            make_event(TraceKind::Checkpoint, "bar", vec![]),
            make_event(TraceKind::Exit, "foo", vec![]),
        ];

        let collapsed = collapse_recursive(&events);
        assert_eq!(collapsed.len(), 1);
        assert!(matches!(collapsed[0], CollapsedOutput::Block(_)));
    }

    #[test]
    fn test_repeated_span_collapses() {
        let events = vec![
            // First span
            make_event(TraceKind::Enter, "poll", vec![("id", "1")]),
            make_event(TraceKind::Checkpoint, "phase", vec![]),
            make_event(TraceKind::Exit, "poll", vec![]),
            // Second span (same structure, different id)
            make_event(TraceKind::Enter, "poll", vec![("id", "2")]),
            make_event(TraceKind::Checkpoint, "phase", vec![]),
            make_event(TraceKind::Exit, "poll", vec![]),
            // Third span
            make_event(TraceKind::Enter, "poll", vec![("id", "3")]),
            make_event(TraceKind::Checkpoint, "phase", vec![]),
            make_event(TraceKind::Exit, "poll", vec![]),
        ];

        let collapsed = collapse_recursive(&events);
        // Should be: Block + Collapsed indicator
        assert_eq!(collapsed.len(), 2);
        assert!(matches!(collapsed[0], CollapsedOutput::Block(_)));
        assert!(matches!(
            collapsed[1],
            CollapsedOutput::Collapsed { count: 2, .. }
        ));

        // Check delta includes "id"
        if let CollapsedOutput::Collapsed { deltas, .. } = &collapsed[1] {
            assert!(deltas.contains(&"id".to_string()));
        }
    }

    #[test]
    fn test_different_structure_no_collapse() {
        let events = vec![
            // First span
            make_event(TraceKind::Enter, "foo", vec![]),
            make_event(TraceKind::Checkpoint, "a", vec![]),
            make_event(TraceKind::Exit, "foo", vec![]),
            // Second span (different structure - different checkpoint)
            make_event(TraceKind::Enter, "foo", vec![]),
            make_event(TraceKind::Checkpoint, "b", vec![]),
            make_event(TraceKind::Exit, "foo", vec![]),
        ];

        let collapsed = collapse_recursive(&events);
        // Different structure = no collapse
        assert_eq!(collapsed.len(), 2);
        assert!(matches!(collapsed[0], CollapsedOutput::Block(_)));
        assert!(matches!(collapsed[1], CollapsedOutput::Block(_)));
    }

    #[test]
    fn test_nested_spans() {
        let events = vec![
            make_event(TraceKind::Enter, "outer", vec![]),
            make_event(TraceKind::Enter, "inner", vec![("x", "1")]),
            make_event(TraceKind::Exit, "inner", vec![]),
            make_event(TraceKind::Enter, "inner", vec![("x", "2")]),
            make_event(TraceKind::Exit, "inner", vec![]),
            make_event(TraceKind::Exit, "outer", vec![]),
        ];

        let collapsed = collapse_recursive(&events);
        // Outer span should contain collapsed inner spans
        assert_eq!(collapsed.len(), 1);
        if let CollapsedOutput::Block(block) = &collapsed[0] {
            // Inner should be: Block + Collapsed
            assert_eq!(block.inner.len(), 2);
        }
    }

    #[test]
    fn test_orphan_events() {
        let events = vec![
            make_event(TraceKind::Checkpoint, "orphan1", vec![]),
            make_event(TraceKind::Enter, "span", vec![]),
            make_event(TraceKind::Exit, "span", vec![]),
            make_event(TraceKind::Checkpoint, "orphan2", vec![]),
        ];

        let collapsed = collapse_recursive(&events);
        // Should have: Block + 2 Singles (orphans)
        assert_eq!(collapsed.len(), 3);
    }
}
