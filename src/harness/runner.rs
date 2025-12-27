//! Test runner for VTR tests
//!
//! The `run_test()` function wraps test execution, capturing signals
//! and traces, and producing a `VtrTestResult`.

use std::panic::{catch_unwind, AssertUnwindSafe};
use super::{VtrTestResult, with_context};

/// Run a test function, capturing signals and traces
///
/// This is called by the `#[vtr::test]` generated wrapper.
/// It:
/// 1. Establishes a VtrContext for signal collection
/// 2. Runs the test (catching panics)
/// 3. Collects results and traces
/// 4. Returns VtrTestResult
pub fn run_test<F>(test_fn: F) -> VtrTestResult
where
    F: FnOnce() -> Result<(), Box<dyn std::error::Error>> + std::panic::UnwindSafe,
{
    let ((result, context), duration) = {
        let start = std::time::Instant::now();
        let (test_result, context) = with_context(|| {
            catch_unwind(AssertUnwindSafe(test_fn))
        });
        let duration = start.elapsed();
        ((test_result, context), duration)
    };

    match result {
        Ok(Ok(())) => VtrTestResult::pass()
            .with_signals(context.signals)
            .with_duration(duration),
        Ok(Err(e)) => VtrTestResult::fail(e.to_string())
            .with_signals(context.signals)
            .with_duration(duration),
        Err(panic) => {
            let msg = if let Some(s) = panic.downcast_ref::<&str>() {
                s.to_string()
            } else if let Some(s) = panic.downcast_ref::<String>() {
                s.clone()
            } else {
                "test panicked".to_string()
            };
            VtrTestResult::fail(format!("panic: {}", msg))
                .with_signals(context.signals)
                .with_duration(duration)
        }
    }
}

/// Run a test function that returns ()
pub fn run_test_unit<F>(test_fn: F) -> VtrTestResult
where
    F: FnOnce() + std::panic::UnwindSafe,
{
    run_test(|| {
        test_fn();
        Ok(())
    })
}
