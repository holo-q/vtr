//! VTR prelude - convenient imports for test files
//!
//! This module provides a curated set of imports that cover most VTR usage patterns.
//! Import with `use vtr::prelude::*;` in test files to get everything you need.
//!
//! # Example
//!
//! ```rust,ignore
//! use vtr::prelude::*;
//!
//! #[vtr::test]
//! fn my_test() -> Result<(), Box<dyn std::error::Error>> {
//!     vtr::signal!("metric", 42.0, target: 50.0, maximize);
//!     vtr::checkpoint!("milestone reached");
//!     Ok(())
//! }
//! ```

// Core types - verifier and tracer abstractions
pub use crate::core::{
    VerifyResult,
    TraceEvent,
};

// Signals - multi-dimensional reward signals
pub use crate::signals::{
    Direction,
    RewardSignal,
    BinarySignal,
    ScalarSignal,
    VectorSignal,
    GradientSignal,
};

// Test harness - #[vtr::test] support and context
pub use crate::harness::{
    VtrTestCase,
    VtrTestResult,
    VtrContext,
    VtrReport,
    emit_signal,
    with_context,
};

// Collector API - ergonomic test result collection
pub use crate::{
    TestResult,
    TestCollector,
    TestResults,
};

// Tracing - execution trace types and utilities
pub use crate::trace::{
    TraceKind,
    current_depth,
    DepthGuard,
    VtrFormat,
    VtrLayer,
    RingBuffer,
    TraceSnapshot,
    // Correlation - trace IDs for cross-boundary tracking
    with_trace_id,
    generate_trace_id,
    current_trace_id,
    CorrelationId,
};

// Re-export the test attribute macro
// Users can write #[vtr::test] thanks to the re-export in lib.rs,
// but we also include it here for completeness
pub use crate::test;

// Note: Trace macros (state!, decision!, boundary!, effect!, checkpoint!)
// are #[macro_export] and available at crate root automatically.
// The signal! macro is also #[macro_export] and available at crate root.
