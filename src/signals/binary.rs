use super::{Direction, RewardSignal};

/// Classic pass/fail signal (1-bit)
///
/// The simplest reward signal - binary success/failure.
/// Despite its simplicity, this is the foundational signal type.
/// All other signals ultimately reduce to "did we hit the target?"
#[derive(Debug, Clone)]
pub struct BinarySignal {
    pub name: String,
    pub passed: bool,
    pub detail: String,
}

impl BinarySignal {
    /// Create a passing signal
    pub fn pass(name: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            passed: true,
            detail: detail.into(),
        }
    }

    /// Create a failing signal
    pub fn fail(name: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            passed: false,
            detail: detail.into(),
        }
    }

    /// Create a signal based on a condition
    pub fn check(
        name: impl Into<String>,
        passed: bool,
        pass_detail: impl Into<String>,
        fail_detail: impl Into<String>,
    ) -> Self {
        Self {
            name: name.into(),
            passed,
            detail: if passed {
                pass_detail.into()
            } else {
                fail_detail.into()
            },
        }
    }

    /// Get the detail/reason for this signal
    pub fn reason(&self) -> Option<&str> {
        if self.detail.is_empty() {
            None
        } else {
            Some(&self.detail)
        }
    }
}

impl RewardSignal for BinarySignal {
    fn name(&self) -> &str {
        &self.name
    }

    fn value(&self) -> f64 {
        if self.passed {
            1.0
        } else {
            0.0
        }
    }

    fn normalized(&self) -> f64 {
        self.value()
    }

    fn direction(&self) -> Direction {
        Direction::Maximize
    }

    fn target_met(&self) -> bool {
        self.passed
    }
}
