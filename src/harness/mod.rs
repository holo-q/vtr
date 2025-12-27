//! Test harness infrastructure for VTR
//!
//! Provides the test execution context, signal collection, and macro support
//! for the #[vtr::test] attribute and signal!() emission.

mod context;
mod types;
mod report;
mod runner;
mod macros;  // Defines signal! macro

#[cfg(test)]
mod macros_test;  // Tests for signal! macro

pub use context::{VtrContext, emit_signal, with_context, has_context};
pub use types::{VtrTestCase, VtrTestResult};
pub use report::VtrReport;
pub use runner::run_test;

// The signal! macro is #[macro_export] so it's at crate root automatically
