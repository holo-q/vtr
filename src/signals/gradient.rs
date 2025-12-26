use super::{Direction, RewardSignal};

/// Gradient signal showing direction of change vs baseline
///
/// When iterating on code, we care about *improvement* - did the new
/// version get better or worse? Gradient signals capture this by
/// comparing current value against a baseline.
///
/// This is critical for AI-driven development: we're not just asking
/// "is this good?", we're asking "is this *better* than before?"
///
/// Example: Refactoring iteration
/// - Baseline: 250ms average latency
/// - Current: 180ms average latency
/// - Delta: +70ms improvement (positive = better)
#[derive(Debug, Clone)]
pub struct GradientSignal {
    pub name: String,
    pub current: f64,
    pub baseline: f64,
    pub direction: Direction,
}

impl GradientSignal {
    /// Create a new gradient signal
    pub fn new(
        name: impl Into<String>,
        current: f64,
        baseline: f64,
        direction: Direction,
    ) -> Self {
        Self {
            name: name.into(),
            current,
            baseline,
            direction,
        }
    }

    /// Improvement amount (positive = improved)
    ///
    /// The delta is always oriented so that positive = improvement:
    /// - Minimize: baseline - current (lower is better, so reduction is positive)
    /// - Maximize: current - baseline (higher is better, so increase is positive)
    /// - Target: distance reduction (closer to target is positive)
    pub fn delta(&self) -> f64 {
        match self.direction {
            Direction::Minimize => self.baseline - self.current, // Lower is better
            Direction::Maximize => self.current - self.baseline, // Higher is better
            Direction::Target(t) => {
                let old_dist = (self.baseline - t).abs();
                let new_dist = (self.current - t).abs();
                old_dist - new_dist // Positive if we got closer
            }
        }
    }

    /// Improvement as percentage
    ///
    /// Returns the delta as a percentage of the baseline.
    /// Example: baseline=100ms, current=80ms → -20% (20% reduction)
    /// For minimize metrics, negative % = improvement
    /// For maximize metrics, positive % = improvement
    pub fn delta_percent(&self) -> f64 {
        if self.baseline == 0.0 {
            return 0.0;
        }

        match self.direction {
            Direction::Minimize | Direction::Maximize => {
                ((self.current - self.baseline) / self.baseline.abs()) * 100.0
            }
            Direction::Target(t) => {
                if t == 0.0 {
                    return 0.0;
                }
                let old_dist = (self.baseline - t).abs();
                let new_dist = (self.current - t).abs();
                if old_dist == 0.0 {
                    return 0.0;
                }
                -((new_dist - old_dist) / old_dist) * 100.0
            }
        }
    }

    /// Did we improve?
    pub fn improved(&self) -> bool {
        self.delta() > 0.0
    }

    /// Did we regress?
    pub fn regressed(&self) -> bool {
        self.delta() < 0.0
    }

    /// No change from baseline
    pub fn unchanged(&self) -> bool {
        self.delta().abs() < 0.001
    }
}

impl RewardSignal for GradientSignal {
    fn name(&self) -> &str {
        &self.name
    }

    fn value(&self) -> f64 {
        self.current
    }

    fn normalized(&self) -> f64 {
        // Normalize delta to -1..1 range
        // This is tricky: we need to map improvement to 0..1 scale
        //
        // Strategy: sigmoid-like mapping
        // - 0% change = 0.5
        // - Large improvement = approaches 1.0
        // - Large regression = approaches 0.0

        if self.baseline == 0.0 {
            return 0.5; // Can't measure change from zero
        }

        // Get percentage change
        let percent = self.delta_percent();

        // Adjust for direction:
        // - For Minimize: negative percent = improvement, so invert sign
        // - For Maximize: positive percent = improvement, keep as-is
        // - For Target: already adjusted in delta_percent
        let adjusted_percent = match self.direction {
            Direction::Minimize => -percent,  // Invert so decrease maps to positive
            Direction::Maximize => percent,
            Direction::Target(_) => percent,  // Already correct sign from delta_percent
        };

        // Map using tanh for smooth sigmoid
        // ±10% change maps to ±0.4, ±50% maps to ±0.46, ±100% maps to ±0.48
        let normalized = 0.5 + (adjusted_percent / 100.0).tanh() * 0.5;

        normalized.clamp(0.0, 1.0)
    }

    fn direction(&self) -> Direction {
        self.direction
    }

    fn target_met(&self) -> bool {
        // For gradient signals, "target met" means we improved
        self.improved()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_minimize_gradient() {
        // Latency improved: 100ms → 80ms
        let sig = GradientSignal::new("latency", 80.0, 100.0, Direction::Minimize);
        assert_eq!(sig.delta(), 20.0); // Positive = improvement
        assert!(sig.improved());
        assert!(!sig.regressed());

        // Latency regressed: 100ms → 120ms
        let sig = GradientSignal::new("latency", 120.0, 100.0, Direction::Minimize);
        assert_eq!(sig.delta(), -20.0); // Negative = regression
        assert!(!sig.improved());
        assert!(sig.regressed());
    }

    #[test]
    fn test_maximize_gradient() {
        // Coverage improved: 80% → 90%
        let sig = GradientSignal::new("coverage", 90.0, 80.0, Direction::Maximize);
        assert_eq!(sig.delta(), 10.0); // Positive = improvement
        assert!(sig.improved());

        // Coverage regressed: 80% → 70%
        let sig = GradientSignal::new("coverage", 70.0, 80.0, Direction::Maximize);
        assert_eq!(sig.delta(), -10.0); // Negative = regression
        assert!(sig.regressed());
    }

    #[test]
    fn test_target_gradient() {
        // Got closer to target (100)
        let sig = GradientSignal::new(
            "precision",
            95.0,  // current (5 away from target)
            80.0,  // baseline (20 away from target)
            Direction::Target(100.0),
        );
        assert_eq!(sig.delta(), 15.0); // 20 - 5 = 15 improvement
        assert!(sig.improved());

        // Got farther from target (100)
        let sig = GradientSignal::new(
            "precision",
            70.0,  // current (30 away from target)
            80.0,  // baseline (20 away from target)
            Direction::Target(100.0),
        );
        assert_eq!(sig.delta(), -10.0); // 20 - 30 = -10 regression
        assert!(sig.regressed());
    }

    #[test]
    fn test_delta_percent() {
        // 20% reduction in latency (100ms → 80ms)
        let sig = GradientSignal::new("latency", 80.0, 100.0, Direction::Minimize);
        assert_eq!(sig.delta_percent(), -20.0);

        // 25% increase in coverage (80% → 100%)
        let sig = GradientSignal::new("coverage", 100.0, 80.0, Direction::Maximize);
        assert_eq!(sig.delta_percent(), 25.0);
    }

    #[test]
    fn test_normalized_improvement() {
        // Significant improvement should be > 0.5
        let sig = GradientSignal::new("latency", 50.0, 100.0, Direction::Minimize);
        assert!(sig.normalized() > 0.5);

        // Significant regression should be < 0.5
        let sig = GradientSignal::new("latency", 150.0, 100.0, Direction::Minimize);
        assert!(sig.normalized() < 0.5);

        // No change should be ~0.5
        let sig = GradientSignal::new("latency", 100.0, 100.0, Direction::Minimize);
        let norm = sig.normalized();
        assert!((norm - 0.5).abs() < 0.01);
    }
}
