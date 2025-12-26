//! VTR core protocol - fundamental building blocks for verification, tracing, and reward
//!
//! This module provides the core abstractions for VTR-driven development:
//! - `Verifier`: Run verification and collect signals
//! - `Tracer`: Track execution flow and state transitions
//! - `Reward`: Aggregate signals into actionable metrics
//! - `Prompter`: Generate Claude prompts based on verification results
//! - `Orchestrator`: Coordinate VTR workflow (future: swarm coordination)

pub mod verifier;
pub mod tracer;
pub mod reward;
pub mod prompter;
pub mod orchestrator;

pub use verifier::{VerifyResult, Verifier};
pub use tracer::{TraceEvent, Tracer, TraceCollector};
pub use reward::{RewardVector, ImprovementHint};
pub use prompter::{PromptContext, Prompter};
pub use orchestrator::Orchestrator;
