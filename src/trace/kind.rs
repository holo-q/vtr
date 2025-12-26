//! Trace event semantic categories
//!
//! VTR uses semantic categories, not just severity levels. Categories describe
//! *what kind* of event occurred, not just how important it is.

use std::fmt;

/// ANSI reset code to restore default terminal formatting
pub const RESET: &str = "\x1b[0m";

/// Semantic category for trace events
///
/// Each category has a specific meaning and visual marker:
/// - `Enter`: Function entry (→)
/// - `Exit`: Function exit (←)
/// - `Event`: Generic trace event
/// - `Boundary`: Crossing module/system boundary (magenta)
/// - `State`: State machine transition (◆, yellow)
/// - `Decision`: Branch point taken (?, blue)
/// - `Effect`: Side effect - I/O, mutation (!, red)
/// - `Checkpoint`: Milestone reached (●, green)
/// - `Error`: Error occurred (✗, red bold)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TraceKind {
    /// Function entry (→)
    Enter,
    /// Function exit (←)
    Exit,
    /// Generic trace event
    Event,
    /// Crossing module/system boundary
    Boundary,
    /// State machine transition (◆)
    State,
    /// Branch point taken (?)
    Decision,
    /// Side effect - I/O, mutation (!)
    Effect,
    /// Milestone reached (●)
    Checkpoint,
    /// Error occurred (✗)
    Error,
}

impl TraceKind {
    /// Get the visual marker for this trace kind
    pub fn marker(&self) -> &'static str {
        match self {
            TraceKind::Enter => "→",
            TraceKind::Exit => "←",
            TraceKind::Event => "",
            TraceKind::Boundary => "",
            TraceKind::State => "◆",
            TraceKind::Decision => "?",
            TraceKind::Effect => "!",
            TraceKind::Checkpoint => "●",
            TraceKind::Error => "✗",
        }
    }

    /// Get the ANSI escape code for this trace kind's semantic color
    ///
    /// Returns actual escape sequences for terminal coloring:
    /// - Enter/Exit: cyan for call tree visualization
    /// - Event: default (no color override)
    /// - Boundary: magenta for module/system crossings
    /// - State: yellow for state machine transitions
    /// - Decision: blue for branch points
    /// - Effect: red for side effects (I/O, mutation)
    /// - Checkpoint: green for milestones
    /// - Error: bold red for errors
    pub fn color(&self) -> &'static str {
        match self {
            TraceKind::Enter | TraceKind::Exit => "\x1b[36m",  // cyan
            TraceKind::Event => "",                             // default (no color)
            TraceKind::Boundary => "\x1b[35m",                 // magenta
            TraceKind::State => "\x1b[33m",                    // yellow
            TraceKind::Decision => "\x1b[34m",                 // blue
            TraceKind::Effect => "\x1b[31m",                   // red
            TraceKind::Checkpoint => "\x1b[32m",               // green
            TraceKind::Error => "\x1b[1;31m",                  // bold red
        }
    }
}

impl fmt::Display for TraceKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TraceKind::Enter => write!(f, "enter"),
            TraceKind::Exit => write!(f, "exit"),
            TraceKind::Event => write!(f, "event"),
            TraceKind::Boundary => write!(f, "boundary"),
            TraceKind::State => write!(f, "state"),
            TraceKind::Decision => write!(f, "decision"),
            TraceKind::Effect => write!(f, "effect"),
            TraceKind::Checkpoint => write!(f, "checkpoint"),
            TraceKind::Error => write!(f, "error"),
        }
    }
}
