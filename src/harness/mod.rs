//! Test harness infrastructure for VTR
//!
//! Provides the test execution context, signal collection, and macro support
//! for the #[vtr::test] attribute and signal!() emission.

mod context;
mod macros;
mod report;
mod runner;
mod types; // Defines signal! macro

#[cfg(test)]
mod macros_test; // Tests for signal! macro

pub use context::{emit_signal, has_context, with_context, VtrContext};
pub use report::VtrReport;
pub use runner::run_test;
pub use types::{VtrTestCase, VtrTestResult};

// The signal! macro is #[macro_export] so it's at crate root automatically
