use super::{Direction, RewardSignal};

/// Continuous scalar signal (latency, coverage, etc.)
///
/// Most real-world metrics are continuous scalars:
/// - Latency (minimize)
/// - Memory usage (minimize)
/// - Test coverage (maximize)
/// - Throughput (maximize)
///
/// Normalization maps to 0..1 where 1.0 = target met/exceeded.
#[derive(Debug, Clone)]
pub struct ScalarSignal {
    pub name: String,
    pub value: f64,
    pub target: f64,
    pub direction: Direction,
    pub weight: f64,
    pub unit: Option<String>,
}

impl ScalarSignal {
    /// Create a scalar signal with a value (defaults to maximize, target=1.0)
    pub fn new(name: impl Into<String>, value: f64) -> Self {
        Self {
            name: name.into(),
            value,
            target: 1.0,
            direction: Direction::Maximize,
            weight: 1.0,
            unit: None,
        }
    }

    /// Create a "lower is better" metric (latency, memory)
    pub fn minimize(name: impl Into<String>, value: f64, target: f64) -> Self {
        Self {
            name: name.into(),
            value,
            target,
            direction: Direction::Minimize,
            weight: 1.0,
            unit: None,
        }
    }

    /// Create a "higher is better" metric (coverage, throughput)
    pub fn maximize(name: impl Into<String>, value: f64, target: f64) -> Self {
        Self {
            name: name.into(),
            value,
            target,
            direction: Direction::Maximize,
            weight: 1.0,
            unit: None,
        }
    }

    /// Create a signal targeting a specific value (neither maximize nor minimize)
    ///
    /// Best when value matches target exactly. Used for precision metrics,
    /// timing requirements, or any case where a specific value is optimal.
    pub fn target(name: impl Into<String>, value: f64, target: f64) -> Self {
        Self {
            name: name.into(),
            value,
            target,
            direction: Direction::Target(target),
            weight: 1.0,
            unit: None,
        }
    }

    /// Create a signal with explicit range bounds
    ///
    /// While ScalarSignal doesn't store min/max internally (normalization uses
    /// value/target ratio), this constructor documents expected ranges and
    /// is here for API completeness with the signal! macro.
    pub fn with_range(
        name: impl Into<String>,
        value: f64,
        _min: f64,  // For future use / documentation
        _max: f64,  // For future use / documentation
        target: f64,
        direction: Direction,
    ) -> Self {
        Self {
            name: name.into(),
            value,
            target,
            direction,
            weight: 1.0,
            unit: None,
        }
    }

    /// Set target value
    pub fn with_target(mut self, target: f64) -> Self {
        self.target = target;
        self
    }

    /// Set weight for aggregation
    pub fn with_weight(mut self, weight: f64) -> Self {
        self.weight = weight;
        self
    }

    /// Set unit label (ms, MB, %, etc)
    pub fn with_unit(mut self, unit: impl Into<String>) -> Self {
        self.unit = Some(unit.into());
        self
    }
}

impl RewardSignal for ScalarSignal {
    fn name(&self) -> &str {
        &self.name
    }

    fn value(&self) -> f64 {
        self.value
    }

    fn weight(&self) -> f64 {
        self.weight
    }

    fn direction(&self) -> Direction {
        self.direction
    }

    fn normalized(&self) -> f64 {
        match self.direction {
            // For minimize: target/value (lower value = higher score)
            // Example: target 100ms, value 50ms → 100/50 = 2.0 → clamped to 1.0
            // Example: target 100ms, value 200ms → 100/200 = 0.5
            Direction::Minimize => {
                if self.value <= 0.0 {
                    return 1.0; // Perfect (zero is best for minimize)
                }
                (self.target / self.value).min(1.0).max(0.0)
            }

            // For maximize: value/target (higher value = higher score)
            // Example: target 80% coverage, value 90% → 90/80 = 1.125 → clamped to 1.0
            // Example: target 80% coverage, value 40% → 40/80 = 0.5
            Direction::Maximize => {
                if self.target <= 0.0 {
                    return 0.0; // Can't measure against zero target
                }
                (self.value / self.target).min(1.0).max(0.0)
            }

            // For target: distance from target mapped to 0..1
            // Within 10% of target = 1.0, linearly decay beyond
            Direction::Target(t) => {
                let distance = (self.value - t).abs();
                let tolerance = t.abs() * 0.1; // 10% tolerance
                if distance <= tolerance {
                    1.0
                } else {
                    // Exponential decay beyond tolerance
                    (1.0 - (distance - tolerance) / t.abs()).max(0.0)
                }
            }
        }
    }

    fn target_met(&self) -> bool {
        match self.direction {
            Direction::Minimize => self.value <= self.target,
            Direction::Maximize => self.value >= self.target,
            Direction::Target(t) => (self.value - t).abs() < 0.001,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_minimize_normalization() {
        // Exceeds target (value < target)
        let sig = ScalarSignal::minimize("latency", 50.0, 100.0);
        assert_eq!(sig.normalized(), 1.0);
        assert!(sig.target_met());

        // Meets target exactly
        let sig = ScalarSignal::minimize("latency", 100.0, 100.0);
        assert_eq!(sig.normalized(), 1.0);
        assert!(sig.target_met());

        // Below target (value > target)
        let sig = ScalarSignal::minimize("latency", 200.0, 100.0);
        assert_eq!(sig.normalized(), 0.5);
        assert!(!sig.target_met());
    }

    #[test]
    fn test_maximize_normalization() {
        // Exceeds target
        let sig = ScalarSignal::maximize("coverage", 90.0, 80.0);
        assert_eq!(sig.normalized(), 1.0);
        assert!(sig.target_met());

        // Meets target exactly
        let sig = ScalarSignal::maximize("coverage", 80.0, 80.0);
        assert_eq!(sig.normalized(), 1.0);
        assert!(sig.target_met());

        // Below target
        let sig = ScalarSignal::maximize("coverage", 40.0, 80.0);
        assert_eq!(sig.normalized(), 0.5);
        assert!(!sig.target_met());
    }
}
