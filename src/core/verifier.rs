//! Verification core - the V in VTR
//!
//! The verifier runs tests, collects signals, and produces a structured result
//! that feeds into the reward function and prompt generation.

use super::tracer::TraceEvent;
use crate::signals::{BinarySignal, ScalarSignal, VectorSignal};
use std::time::Duration;

/// Result of running a verification
///
/// Contains all signals (binary, scalar, vector) plus execution traces.
/// This is the canonical output of any VTR verification run.
#[derive(Debug, Clone)]
pub struct VerifyResult {
    /// Overall pass/fail (high-level verdict)
    pub passed: bool,

    /// Binary signal (pass/fail with reason)
    pub binary: BinarySignal,

    /// Scalar metrics (latency, memory, coverage, etc.)
    /// These drive the reward function
    pub scalars: Vec<ScalarSignal>,

    /// Multi-dimensional metrics (confusion matrix, resource utilization, etc.)
    pub vectors: Vec<VectorSignal>,

    /// Execution trace events (state transitions, markers, diagnostics)
    pub traces: Vec<TraceEvent>,

    /// Total elapsed time for this verification run
    pub elapsed: Duration,
}

impl VerifyResult {
    /// Create a passing result with default signals
    pub fn pass() -> Self {
        Self {
            passed: true,
            binary: BinarySignal::pass("verification", "passed"),
            scalars: Vec::new(),
            vectors: Vec::new(),
            traces: Vec::new(),
            elapsed: Duration::ZERO,
        }
    }

    /// Create a failing result with reason
    pub fn fail(reason: impl Into<String>) -> Self {
        Self {
            passed: false,
            binary: BinarySignal::fail("verification", reason),
            scalars: Vec::new(),
            vectors: Vec::new(),
            traces: Vec::new(),
            elapsed: Duration::ZERO,
        }
    }

    /// Get the failure reason if failed
    pub fn reason(&self) -> Option<&str> {
        if self.passed {
            None
        } else {
            Some(&self.binary.detail)
        }
    }

    /// Builder: Add a scalar signal
    pub fn with_scalar(mut self, signal: ScalarSignal) -> Self {
        self.scalars.push(signal);
        self
    }

    /// Builder: Add a vector signal
    pub fn with_vector(mut self, signal: VectorSignal) -> Self {
        self.vectors.push(signal);
        self
    }

    /// Builder: Add a trace event
    pub fn with_trace(mut self, event: TraceEvent) -> Self {
        self.traces.push(event);
        self
    }

    /// Builder: Set elapsed time
    pub fn with_elapsed(mut self, elapsed: Duration) -> Self {
        self.elapsed = elapsed;
        self
    }

    /// Find a scalar signal by name
    pub fn get_scalar(&self, name: &str) -> Option<&ScalarSignal> {
        self.scalars.iter().find(|s| s.name == name)
    }

    /// Find a vector signal by name
    pub fn get_vector(&self, name: &str) -> Option<&VectorSignal> {
        self.vectors.iter().find(|v| v.name == name)
    }

    /// Get all trace events in a specific category
    pub fn traces_in_category(&self, category: &str) -> Vec<&TraceEvent> {
        self.traces
            .iter()
            .filter(|t| t.category == category)
            .collect()
    }
}

/// Trait for things that can be verified
///
/// Implementors run verification logic and produce a VerifyResult.
/// This is the primary extension point for VTR integration.
pub trait Verifier {
    /// Run verification and collect all signals
    fn verify(&self) -> VerifyResult;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verify_result_builder() {
        let result = VerifyResult::pass()
            .with_scalar(ScalarSignal::minimize("latency", 42.0, 100.0))
            .with_elapsed(Duration::from_millis(100));

        assert!(result.passed);
        assert_eq!(result.scalars.len(), 1);
        assert_eq!(result.elapsed, Duration::from_millis(100));
    }

    #[test]
    fn verify_result_fail() {
        let result = VerifyResult::fail("window not found");
        assert!(!result.passed);
    }
}
