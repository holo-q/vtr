//! VTR: Verifier-Trace-Reward Orchestration Protocol
//!
//! VTR provides multi-dimensional reward signals for AI-assisted development.
//! Instead of binary pass/fail, tests produce continuous metrics, traces,
//! and contextual prompts that guide improvement.
//!
//! # Core Concepts
//!
//! - **Verifier**: Runs tests, produces scores
//! - **Tracer**: Captures execution events
//! - **Reward**: Multi-dimensional scoring (scalar, vector, gradient)
//! - **Prompter**: Generates contextual guidance from results
//!
//! # Example
//!
//! ```rust,no_run
//! use vtr::{TestCollector, TestResult, ScalarSignal};
//!
//! let results = TestCollector::new("My Tests")
//!     .add(TestResult::pass("Setup", "initialized"))
//!     .check("Connection", "connected", "failed", || true)
//!     .finish();
//!
//! results.print();
//! results.assert_all_passed();
//! ```
//!
//! # Features
//!
//! - `x11`: X11 testing infrastructure (Xvfb/Xephyr sessions, XTEST input)
//! - `full`: All features enabled

// Core protocol - trait definitions and core abstractions
pub mod core;

// Signal types - multi-dimensional reward signals
pub mod signals;

// Prompt system - contextual guidance generation
pub mod feedback;

// Recurrence patterns - "never done" philosophy
pub mod recurrence;

// Collector and output - ergonomic test result collection and formatting
pub mod collector;
pub mod output;

// Tracing - first-class execution traces with depth and semantic markers
pub mod trace;

// Logging - centralized logging infrastructure with SIGHUP hot-reload
// Provides generic init functions that take paths as arguments
pub mod logging;

// Test harness - #[vtr::test] support
pub mod harness;

// Prelude - convenient imports for test files
pub mod prelude;

// Re-export proc-macros from vtr-macros crate
// This allows users to write #[vtr::test] instead of #[vtr_macros::test]
//
// Test framework:
pub use vtr_macros::test;
//
// Tier 1 instrumentation attributes (lightweight, production-safe):
// Note: Uses `on_` prefix to avoid conflict with declarative macros (checkpoint!, boundary!, effect!)
//
// | Attribute | Purpose |
// |-----------|---------|
// | #[vtr::on_checkpoint("name")] | emit checkpoint on function entry |
// | #[vtr::on_boundary("system")] | emit boundary crossing on entry |
// | #[vtr::on_effect("kind")] | emit effect on entry |
// | #[vtr::instrument] | entry/exit with timing |
// | #[vtr::trace_errors] | emit trace_error on Result::Err return |
pub use vtr_macros::{instrument, on_boundary, on_checkpoint, on_effect, trace_errors};
//
// Tier 2 instrumentation attributes (structural, debug builds):
//
// | Attribute | Purpose |
// |-----------|---------|
// | #[vtr::branches] | inject decision!() at every if/match branch |
// | #[vtr::state_machine("name", observe = "field")] | emit state!() on field changes |
// | #[vtr::async_lifecycle] | track async spawn/complete with duration |
// | #[vtr::resource("name")] | track resource acquire/release with duration |
pub use vtr_macros::{async_lifecycle, branches, resource, state_machine};
//
// Tier 3 instrumentation attributes (feature-gated - EXPENSIVE):
// Enable with: vtr = { features = ["stroboscope"] }
//
// | Attribute | Purpose |
// |-----------|---------|
// | #[vtr::stroboscope] | total execution capture - entry/exit, all let bindings, all branches |
#[cfg(feature = "stroboscope")]
pub use vtr_macros::stroboscope;

// X11 domain (feature-gated) - X11 testing infrastructure
#[cfg(feature = "x11")]
pub mod x11;

// Re-exports for ergonomic API - core types
pub use core::{
    VerifyResult,
    TraceEvent,
};

// Re-exports for ergonomic API - signals
pub use signals::{
    Direction, RewardSignal, Dimension,
    BinarySignal, ScalarSignal, VectorSignal, GradientSignal,
};

// Re-exports for ergonomic API - collector and output
pub use collector::{TestResult, TestCollector, TestResults};
pub use output::{print_results, format_result, print_reward_summary};

// Re-exports for ergonomic API - prompts
pub use feedback::{Trigger, TriggerContext, PromptTemplate, MetaReviewPrompter};

// Re-exports for ergonomic API - recurrence
pub use recurrence::{NeverDone, Action, ActionKind, CoverageAnalyzer, AdversarialGenerator};

// Re-exports for ergonomic API - tracing
pub use trace::{TraceKind, current_depth, DepthGuard, VtrFormat, VtrLayer, RingBuffer, TraceSnapshot};
// Note: trace macros (state!, decision!, etc.) are #[macro_export] and already at crate root

// Re-exports for ergonomic API - correlation (trace IDs for cross-boundary tracking)
pub use trace::{
    with_trace_id, generate_trace_id, current_trace_id, extract_trace_id, CorrelationId,
};

// Re-exports for ergonomic API - harness
pub use harness::{VtrTestCase, VtrTestResult, VtrContext, VtrReport, emit_signal, run_test};

// Re-exports for ergonomic API - logging
pub use logging::{LoggingArgs, LoggingConfig};

// Re-exports for ergonomic API - journald layers (from trace module)
pub use trace::{JournaldLayer, CompactingJournaldLayer, BufferedLayer, LogBuffer, TuiLoggingGuard};

// X11 re-exports when feature enabled
#[cfg(feature = "x11")]
pub use x11::{
    Backend, XSession, XSessionBuilder,
    Input, button,
    Ewmh,
    wait_for, wait_for_count, retry_until, Sync,
    TestWindowBuilder, create_dock_window, DockPosition,
    TestProcess, ProcessState, find_binary,
    Sandbox, apply_env, restore_env,
    Frame, FrameGeometry, ButtonLayout,
    // Differential testing (WM session management)
    WmKind, WmSession, WmSessionBuilder,
    WmStateSnapshot, WindowState,
    ComparisonResult, Deviation, DeviationKind, Tolerance,
    // Differential testing (sequence replay)
    run_differential, run_against_reference, run_sequence_differential,
    DifferentialContext, SequenceBuilder, SequenceEvent, TestSequence,
};
