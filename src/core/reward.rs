//! Reward aggregation - the R in VTR
//!
//! The reward system aggregates signals into a single actionable metric.
//! Each signal contributes a normalized value (0.0 to 1.0) with a weight.
//! The aggregate drives prompt generation and iteration decisions.

use crate::signals::RewardSignal;

/// A vector of reward signals
///
/// This is the collection of all signals from a verification run.
/// Signals are weighted and aggregated to produce a single reward value.
pub struct RewardVector {
    /// All reward signals (scalar, binary, vector components, etc.)
    pub signals: Vec<Box<dyn RewardSignal>>,
}

impl RewardVector {
    /// Create a new empty reward vector
    pub fn new() -> Self {
        Self {
            signals: Vec::new(),
        }
    }

    /// Add a reward signal
    pub fn push(&mut self, signal: impl RewardSignal + 'static) {
        self.signals.push(Box::new(signal));
    }

    /// Add a boxed signal
    pub fn push_boxed(&mut self, signal: Box<dyn RewardSignal>) {
        self.signals.push(signal);
    }

    /// Count of signals
    pub fn len(&self) -> usize {
        self.signals.len()
    }

    /// Check if empty
    pub fn is_empty(&self) -> bool {
        self.signals.is_empty()
    }

    /// Weighted sum aggregate (0.0 to 1.0)
    ///
    /// Each signal contributes: signal.value() * signal.weight()
    /// Result is normalized by total weight.
    pub fn aggregate(&self) -> f64 {
        if self.signals.is_empty() {
            return 0.0;
        }

        let total_weight: f64 = self.signals.iter().map(|s| s.weight()).sum();
        if total_weight == 0.0 {
            return 0.0;
        }

        let weighted_sum: f64 = self
            .signals
            .iter()
            .map(|s| s.value() * s.weight())
            .sum();

        weighted_sum / total_weight
    }

    /// Check if all targets met
    ///
    /// Returns true if every signal's target is met (via target_met()).
    pub fn all_targets_met(&self) -> bool {
        self.signals.iter().all(|s| s.target_met())
    }

    /// Generate improvement hints
    ///
    /// For each signal below target, produce a hint with current value
    /// and a suggestion for improvement.
    ///
    /// Note: This relies on accessing the underlying signal types to get target values.
    /// Since RewardSignal trait doesn't expose target(), we can only detect
    /// failures via target_met(). For detailed hints, cast to concrete types.
    pub fn improvement_hints(&self) -> Vec<ImprovementHint> {
        self.signals
            .iter()
            .filter(|s| !s.target_met())
            .map(|s| {
                // Generic hint - concrete signal types can provide better detail
                ImprovementHint {
                    signal_name: s.name().to_string(),
                    current: s.value(),
                    target: f64::NAN, // Unknown without concrete type
                    suggestion: format!(
                        "{} is {:.2} (target not met)",
                        s.name(),
                        s.value(),
                    ),
                }
            })
            .collect()
    }

    /// Get signals below target threshold
    pub fn below_target(&self) -> Vec<&dyn RewardSignal> {
        self.signals
            .iter()
            .filter(|s| !s.target_met())
            .map(|s| s.as_ref())
            .collect()
    }

    /// Get signals above target threshold
    pub fn above_target(&self) -> Vec<&dyn RewardSignal> {
        self.signals
            .iter()
            .filter(|s| s.target_met())
            .map(|s| s.as_ref())
            .collect()
    }
}

impl Default for RewardVector {
    fn default() -> Self {
        Self::new()
    }
}

/// A hint for how to improve a signal
#[derive(Debug, Clone)]
pub struct ImprovementHint {
    /// Name of the signal
    pub signal_name: String,

    /// Current value
    pub current: f64,

    /// Target value
    pub target: f64,

    /// Human-readable suggestion
    pub suggestion: String,
}

impl ImprovementHint {
    /// Gap between current and target (absolute)
    pub fn gap(&self) -> f64 {
        self.target - self.current
    }

    /// Gap as percentage of target
    pub fn gap_percent(&self) -> f64 {
        (self.target - self.current) / self.target * 100.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signals::ScalarSignal;

    #[test]
    fn reward_vector_aggregate() {
        let mut rv = RewardVector::new();
        // Maximize metrics: value/target normalized
        rv.push(ScalarSignal::maximize("a", 0.8, 1.0)); // 0.8/1.0 = 0.8
        rv.push(ScalarSignal::maximize("b", 0.6, 1.0)); // 0.6/1.0 = 0.6

        let agg = rv.aggregate();
        assert!((agg - 0.7).abs() < 0.01); // (0.8 + 0.6) / 2
    }

    #[test]
    fn reward_vector_targets() {
        let mut rv = RewardVector::new();
        rv.push(ScalarSignal::maximize("pass", 1.0, 0.9)); // Exceeds target
        rv.push(ScalarSignal::maximize("fail", 0.5, 0.9)); // Below target

        assert!(!rv.all_targets_met());

        let hints = rv.improvement_hints();
        assert_eq!(hints.len(), 1);
        assert_eq!(hints[0].signal_name, "fail");
    }

    #[test]
    fn improvement_hint_gap() {
        let hint = ImprovementHint {
            signal_name: "latency".to_string(),
            current: 0.6,
            target: 0.9,
            suggestion: "reduce latency".to_string(),
        };

        assert!((hint.gap() - 0.3).abs() < 0.01);
        assert!((hint.gap_percent() - 33.33).abs() < 0.1);
    }
}
