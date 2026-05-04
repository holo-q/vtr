//! Test collector with fluent API
//!
//! Provides a builder pattern for collecting test results and producing
//! VTR-formatted output. This is an evolution of the xephyr-rs vtr.rs
//! collector, now with enhanced signal support and cleaner ergonomics.
//!
//! # Example
//!
//! ```rust,ignore
//! use vtr::{TestCollector, TestResult};
//!
//! let results = TestCollector::new("Window Manager Tests")
//!     .run("process_alive", || {
//!         // Check if process exists
//!         if process_running("howm") {
//!             Ok(())
//!         } else {
//!             Err("Process not found".to_string())
//!         }
//!     })
//!     .check(
//!         "window_count",
//!         "Expected number of windows",
//!         "Wrong window count",
//!         || count_windows() == 3
//!     )
//!     .trace("cleanup", "kill_process", "SIGTERM sent")
//!     .finish();
//!
//! results.print();
//! results.assert_all_passed();
//! ```

use crate::core::{TraceEvent, VerifyResult};
use crate::signals::{BinarySignal, ScalarSignal};
use std::time::{Duration, Instant};

/// A single test result (legacy compatibility + new rewards)
///
/// Each test is a binary pass/fail with optional scalar metrics.
/// The TestResult bridges the gap between simple boolean tests
/// and rich multi-dimensional verification.
#[derive(Debug, Clone)]
pub struct TestResult {
    /// Short name for the test (e.g., "process_alive", "window_focus")
    pub name: String,

    /// Whether the test passed
    pub passed: bool,

    /// Detail message (success description or error)
    pub detail: String,

    /// Optional scalar metrics collected during test
    pub metrics: Vec<ScalarSignal>,
}

impl TestResult {
    /// Create a passing result
    pub fn pass(name: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            passed: true,
            detail: detail.into(),
            metrics: vec![],
        }
    }

    /// Create a failing result
    pub fn fail(name: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            passed: false,
            detail: detail.into(),
            metrics: vec![],
        }
    }

    /// Create from boolean condition
    pub fn check(
        name: impl Into<String>,
        passed: bool,
        pass_detail: impl Into<String>,
        fail_detail: impl Into<String>,
    ) -> Self {
        if passed {
            Self::pass(name, pass_detail)
        } else {
            Self::fail(name, fail_detail)
        }
    }

    /// Add a metric (builder pattern)
    pub fn with_metric(mut self, metric: ScalarSignal) -> Self {
        self.metrics.push(metric);
        self
    }

    /// Convert to binary signal
    pub fn to_binary(&self) -> BinarySignal {
        if self.passed {
            BinarySignal::pass(&self.name, &self.detail)
        } else {
            BinarySignal::fail(&self.name, &self.detail)
        }
    }
}

/// Builder for collecting test results
///
/// Fluent API for running tests and collecting results. Each method
/// returns `self` for chaining. Call `.finish()` to get TestResults.
#[derive(Debug)]
pub struct TestCollector {
    /// Title for the test suite
    title: String,

    /// Accumulated test results
    results: Vec<TestResult>,

    /// Start time for elapsed tracking
    start_time: Instant,

    /// Trace events collected during tests
    traces: Vec<TraceEvent>,
}

impl TestCollector {
    /// Create a new collector with title
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            results: Vec::new(),
            start_time: Instant::now(),
            traces: Vec::new(),
        }
    }

    /// Add a pre-computed result
    pub fn add(mut self, result: TestResult) -> Self {
        self.results.push(result);
        self
    }

    /// Run a test that returns Result<(), String>
    ///
    /// The test closure should return Ok(()) on success or Err(msg) on failure.
    /// This is the most ergonomic form for tests that can fail with a message.
    pub fn run<F>(mut self, name: impl Into<String>, test: F) -> Self
    where
        F: FnOnce() -> Result<(), String>,
    {
        let name = name.into();
        let result = match test() {
            Ok(()) => TestResult::pass(&name, "✓"),
            Err(e) => TestResult::fail(&name, e),
        };
        self.results.push(result);
        self
    }

    /// Run a test with bool return
    ///
    /// Provide separate detail messages for pass/fail cases.
    /// The condition closure returns true for pass, false for fail.
    pub fn check<F>(
        mut self,
        name: impl Into<String>,
        pass_detail: impl Into<String>,
        fail_detail: impl Into<String>,
        condition: F,
    ) -> Self
    where
        F: FnOnce() -> bool,
    {
        let result = TestResult::check(name, condition(), pass_detail, fail_detail);
        self.results.push(result);
        self
    }

    /// Add a trace event
    ///
    /// Traces are breadcrumbs that help understand what happened during tests.
    /// They're especially valuable for debugging failures. The event is timestamped
    /// automatically with the current Instant.
    pub fn trace(
        mut self,
        category: &'static str,
        name: &'static str,
        data: impl Into<String>,
    ) -> Self {
        self.traces.push(TraceEvent::new(category, name, data));
        self
    }

    /// Finish and return collected results
    ///
    /// Consumes the collector and returns TestResults with elapsed time.
    pub fn finish(self) -> TestResults {
        TestResults {
            title: self.title,
            results: self.results,
            elapsed: self.start_time.elapsed(),
            traces: self.traces,
        }
    }
}

/// Collected test results
///
/// Immutable snapshot of test execution. Provides methods for
/// inspection, printing, and conversion to VerifyResult.
#[derive(Debug)]
pub struct TestResults {
    /// Test suite title
    pub title: String,

    /// All test results
    pub results: Vec<TestResult>,

    /// Total elapsed time
    pub elapsed: Duration,

    /// Trace events
    pub traces: Vec<TraceEvent>,
}

impl TestResults {
    /// Print in VTR format
    ///
    /// Produces colorful terminal output with clear pass/fail status,
    /// individual test results, and summary statistics.
    pub fn print(&self) {
        crate::output::print_results(&self.title, &self.results, self.elapsed);
    }

    /// Check if all passed
    pub fn all_passed(&self) -> bool {
        self.results.iter().all(|r| r.passed)
    }

    /// Number of passed tests
    pub fn passed_count(&self) -> usize {
        self.results.iter().filter(|r| r.passed).count()
    }

    /// Total number of tests
    pub fn total_count(&self) -> usize {
        self.results.len()
    }

    /// Assert all passed (panics with output if not)
    ///
    /// Call this at the end of integration tests to fail the test
    /// if any checks failed. Prints VTR output before panicking.
    pub fn assert_all_passed(&self) {
        if !self.all_passed() {
            self.print();
            panic!("Some tests failed - see VTR output above");
        }
    }

    /// Convert to VerifyResult
    ///
    /// Bridges to the core VTR type for downstream processing.
    /// Aggregates all metrics and traces into a single result.
    pub fn to_verify_result(&self) -> VerifyResult {
        let binary = if self.all_passed() {
            BinarySignal::pass(
                "suite",
                format!("{}/{} passed", self.passed_count(), self.total_count()),
            )
        } else {
            BinarySignal::fail(
                "suite",
                format!("{}/{} passed", self.passed_count(), self.total_count()),
            )
        };

        let scalars: Vec<ScalarSignal> = self
            .results
            .iter()
            .flat_map(|r| r.metrics.clone())
            .collect();

        VerifyResult {
            passed: self.all_passed(),
            binary,
            scalars,
            vectors: vec![],
            traces: self.traces.clone(),
            elapsed: self.elapsed,
        }
    }
}
