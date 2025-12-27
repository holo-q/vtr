use std::time::Duration;
use crate::signals::ScalarSignal;
use crate::trace::TraceSnapshot;

/// A registered VTR test case
///
/// These are collected at compile-time via `inventory::submit!`
/// and iterated by the test harness at runtime.
pub struct VtrTestCase {
    /// Test function name
    pub name: &'static str,
    /// Module path (from `module_path!()`)
    pub module: &'static str,
    /// Source file (from `file!()`)
    pub file: &'static str,
    /// Source line (from `line!()`)
    pub line: u32,
    /// The test function wrapped to return VtrTestResult
    pub test_fn: fn() -> VtrTestResult,
    /// Whether the test should panic
    pub should_panic: bool,
    /// Whether the test is ignored
    pub ignore: bool,
    /// Optional timeout
    pub timeout: Option<Duration>,
}

/// Result of running a single VTR test
#[derive(Debug, Default)]
pub struct VtrTestResult {
    /// Whether the test passed
    pub passed: bool,
    /// Signals emitted during the test
    pub signals: Vec<ScalarSignal>,
    /// Trace snapshots (materialized on failure)
    pub traces: Vec<TraceSnapshot>,
    /// Test duration
    pub duration: Duration,
    /// Error message if failed
    pub error: Option<String>,
}

impl VtrTestResult {
    /// Create a passing result
    pub fn pass() -> Self {
        Self {
            passed: true,
            ..Default::default()
        }
    }

    /// Create a failing result
    pub fn fail(error: impl Into<String>) -> Self {
        Self {
            passed: false,
            error: Some(error.into()),
            ..Default::default()
        }
    }

    /// Set signals
    pub fn with_signals(mut self, signals: Vec<ScalarSignal>) -> Self {
        self.signals = signals;
        self
    }

    /// Set traces
    pub fn with_traces(mut self, traces: Vec<TraceSnapshot>) -> Self {
        self.traces = traces;
        self
    }

    /// Set duration
    pub fn with_duration(mut self, duration: Duration) -> Self {
        self.duration = duration;
        self
    }
}
