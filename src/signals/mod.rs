//! Reward signal types for VTR
//!
//! Signals represent the multi-dimensional output of verification.
//! Beyond binary pass/fail, we capture continuous metrics, vectors,
//! and gradients that guide AI improvement.

mod binary;
mod gradient;
mod scalar;
mod vector;

pub use binary::BinarySignal;
pub use gradient::GradientSignal;
pub use scalar::ScalarSignal;
pub use vector::{Dimension, VectorSignal};

/// Direction hint for optimization
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Direction {
    /// Higher is better (coverage, throughput)
    Maximize,
    /// Lower is better (latency, memory, LOC)
    Minimize,
    /// Target a specific value
    Target(f64),
}

/// A reward signal from verification
pub trait RewardSignal: Send + Sync {
    /// Human-readable name
    fn name(&self) -> &str;

    /// Raw value (domain-specific units)
    fn value(&self) -> f64;

    /// Normalize to 0.0..1.0 (higher = better)
    fn normalized(&self) -> f64;

    /// Weight for aggregation (default 1.0)
    fn weight(&self) -> f64 {
        1.0
    }

    /// Direction for improvement
    fn direction(&self) -> Direction;

    /// Whether target is met
    fn target_met(&self) -> bool;
}
