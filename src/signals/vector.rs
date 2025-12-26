use super::{Direction, RewardSignal};

/// Multi-dimensional signal for pareto frontier tracking
///
/// When optimizing for multiple competing objectives (speed vs memory,
/// coverage vs LOC), we can't reduce to a single scalar. Instead, we
/// track points on the pareto frontier - solutions where you can't
/// improve one dimension without regressing another.
///
/// Example: Test suite optimization
/// - Dimension 1: Coverage (maximize)
/// - Dimension 2: Runtime (minimize)
/// - Dimension 3: LOC (minimize)
#[derive(Debug, Clone)]
pub struct VectorSignal {
    pub name: String,
    pub dimensions: Vec<Dimension>,
}

#[derive(Debug, Clone)]
pub struct Dimension {
    pub name: String,
    pub value: f64,
    pub target: f64,
    pub direction: Direction,
    pub weight: f64,
}

impl Dimension {
    /// Create a "lower is better" dimension
    pub fn minimize(name: impl Into<String>, value: f64, target: f64) -> Self {
        Self {
            name: name.into(),
            value,
            target,
            direction: Direction::Minimize,
            weight: 1.0,
        }
    }

    /// Create a "higher is better" dimension
    pub fn maximize(name: impl Into<String>, value: f64, target: f64) -> Self {
        Self {
            name: name.into(),
            value,
            target,
            direction: Direction::Maximize,
            weight: 1.0,
        }
    }

    /// Set weight for this dimension
    pub fn with_weight(mut self, weight: f64) -> Self {
        self.weight = weight;
        self
    }

    /// Normalize this dimension to 0..1 (higher = better)
    fn normalized(&self) -> f64 {
        match self.direction {
            Direction::Minimize => {
                if self.value <= 0.0 {
                    return 1.0;
                }
                (self.target / self.value).min(1.0).max(0.0)
            }
            Direction::Maximize => {
                if self.target <= 0.0 {
                    return 0.0;
                }
                (self.value / self.target).min(1.0).max(0.0)
            }
            Direction::Target(t) => {
                let distance = (self.value - t).abs();
                let tolerance = t.abs() * 0.1;
                if distance <= tolerance {
                    1.0
                } else {
                    (1.0 - (distance - tolerance) / t.abs()).max(0.0)
                }
            }
        }
    }

    /// Whether this dimension meets its target
    fn target_met(&self) -> bool {
        match self.direction {
            Direction::Minimize => self.value <= self.target,
            Direction::Maximize => self.value >= self.target,
            Direction::Target(t) => (self.value - t).abs() < 0.001,
        }
    }

    /// Check if this dimension is better than another
    /// (used for pareto dominance check)
    fn better_than(&self, other: &Dimension) -> bool {
        match self.direction {
            Direction::Minimize => self.value < other.value,
            Direction::Maximize => self.value > other.value,
            Direction::Target(t) => {
                let self_dist = (self.value - t).abs();
                let other_dist = (other.value - t).abs();
                self_dist < other_dist
            }
        }
    }
}

impl VectorSignal {
    /// Create a new vector signal
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            dimensions: Vec::new(),
        }
    }

    /// Add a dimension (builder pattern)
    pub fn dimension(mut self, dim: Dimension) -> Self {
        self.dimensions.push(dim);
        self
    }

    /// Check if this point dominates another (pareto dominance)
    ///
    /// Point A dominates point B if:
    /// - A is better than or equal to B in all dimensions
    /// - A is strictly better than B in at least one dimension
    pub fn dominates(&self, other: &VectorSignal) -> bool {
        if self.dimensions.len() != other.dimensions.len() {
            return false;
        }

        let mut strictly_better_in_one = false;

        for (self_dim, other_dim) in self.dimensions.iter().zip(&other.dimensions) {
            if self_dim.better_than(other_dim) {
                strictly_better_in_one = true;
            } else if other_dim.better_than(self_dim) {
                // Worse in this dimension - can't dominate
                return false;
            }
        }

        strictly_better_in_one
    }

    /// Get the dimension values as a vec (for external analysis)
    pub fn values(&self) -> Vec<f64> {
        self.dimensions.iter().map(|d| d.value).collect()
    }

    /// Get normalized values (0..1, higher = better)
    pub fn normalized_values(&self) -> Vec<f64> {
        self.dimensions.iter().map(|d| d.normalized()).collect()
    }
}

impl RewardSignal for VectorSignal {
    fn name(&self) -> &str {
        &self.name
    }

    fn value(&self) -> f64 {
        // For single scalar output, use normalized weighted sum
        self.normalized()
    }

    fn normalized(&self) -> f64 {
        if self.dimensions.is_empty() {
            return 0.0;
        }

        // Weighted sum of normalized dimension values
        let total_weight: f64 = self.dimensions.iter().map(|d| d.weight).sum();
        if total_weight <= 0.0 {
            return 0.0;
        }

        let weighted_sum: f64 = self.dimensions
            .iter()
            .map(|d| d.normalized() * d.weight)
            .sum();

        weighted_sum / total_weight
    }

    fn direction(&self) -> Direction {
        // Multi-dimensional signals always "maximize" the aggregate score
        Direction::Maximize
    }

    fn target_met(&self) -> bool {
        // All dimensions must meet their targets
        self.dimensions.iter().all(|d| d.target_met())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pareto_dominance() {
        // Point A: coverage=90, runtime=100ms
        let a = VectorSignal::new("test_suite_a")
            .dimension(Dimension::maximize("coverage", 90.0, 80.0))
            .dimension(Dimension::minimize("runtime_ms", 100.0, 200.0));

        // Point B: coverage=80, runtime=150ms (A dominates B)
        let b = VectorSignal::new("test_suite_b")
            .dimension(Dimension::maximize("coverage", 80.0, 80.0))
            .dimension(Dimension::minimize("runtime_ms", 150.0, 200.0));

        assert!(a.dominates(&b));
        assert!(!b.dominates(&a));

        // Point C: coverage=95, runtime=120ms (neither dominates)
        let c = VectorSignal::new("test_suite_c")
            .dimension(Dimension::maximize("coverage", 95.0, 80.0))
            .dimension(Dimension::minimize("runtime_ms", 120.0, 200.0));

        assert!(!a.dominates(&c)); // C has better coverage but worse runtime
        assert!(!c.dominates(&a)); // A has better runtime but worse coverage
    }

    #[test]
    fn test_weighted_aggregation() {
        let sig = VectorSignal::new("balanced")
            .dimension(
                Dimension::maximize("coverage", 80.0, 80.0)
                    .with_weight(2.0) // Coverage weighted 2x
            )
            .dimension(
                Dimension::minimize("runtime_ms", 100.0, 100.0)
                    .with_weight(1.0)
            );

        // Both dimensions at target, so normalized = 1.0 regardless of weights
        assert_eq!(sig.normalized(), 1.0);
        assert!(sig.target_met());
    }
}
