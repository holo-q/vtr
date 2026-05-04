//! VTR core protocol - fundamental building blocks for verification, tracing, and reward
//!
//! This module provides the core abstractions for VTR-driven development:
//! - `Verifier`: Run verification and collect signals
//! - `Tracer`: Track execution flow and state transitions
//! - `Reward`: Aggregate signals into actionable metrics
//! - `Prompter`: Generate Claude prompts based on verification results
//! - `Orchestrator`: Coordinate VTR workflow (future: swarm coordination)

pub mod orchestrator;
pub mod prompter;
pub mod reward;
pub mod tracer;
pub mod verifier;

pub use orchestrator::Orchestrator;
pub use prompter::{PromptContext, Prompter};
pub use reward::{ImprovementHint, RewardVector};
pub use tracer::{TraceCollector, TraceEvent, Tracer};
pub use verifier::{Verifier, VerifyResult};
