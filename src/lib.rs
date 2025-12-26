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
pub mod prompts;

// Recurrence patterns - "never done" philosophy
pub mod recurrence;

// Collector and output - ergonomic test result collection and formatting
pub mod collector;
pub mod output;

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
    Direction, RewardSignal,
    BinarySignal, ScalarSignal, VectorSignal, GradientSignal,
};

// Re-exports for ergonomic API - collector and output
pub use collector::{TestResult, TestCollector, TestResults};
pub use output::{print_results, format_result, print_reward_summary};

// Re-exports for ergonomic API - prompts
pub use prompts::{MetaTrigger, TriggerContext, PromptTemplate, MetaReviewPrompter};

// Re-exports for ergonomic API - recurrence
pub use recurrence::{NeverDone, Action, ActionKind, CoverageAnalyzer, AdversarialGenerator};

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
};
