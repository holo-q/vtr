//! Recurrence patterns - the "never done" philosophy
//!
//! Even when tests pass, VTR suggests improvements. This module
//! provides hooks for continuous improvement: coverage gaps,
//! mutation testing, adversarial inputs, and more.
//!
//! # Philosophy
//!
//! Passing tests are the beginning, not the end. The recurrence system:
//! - Identifies coverage gaps even at 95%+ coverage
//! - Suggests mutation testing to verify test quality
//! - Generates adversarial inputs to find edge cases
//! - Proposes meta-review triggers for structural changes
//!
//! # Example
//!
//! ```rust,ignore
//! use vtr::recurrence::{NeverDone, ActionKind};
//! use vtr::VerifyResult;
//!
//! let never_done = NeverDone::new()
//!     .coverage_target(0.95)
//!     .mutation_score_target(0.80);
//!
//! // Even when tests pass, get improvement suggestions
//! let result = VerifyResult::default(); // passed, but...
//! let actions = never_done.generate_actions(&result);
//!
//! for action in actions {
//!     match action.kind {
//!         ActionKind::Prompt => println!("💭 {}", action.message),
//!         ActionKind::Task => println!("📋 {}", action.message),
//!         ActionKind::MetaReview => println!("🔍 {}", action.message),
//!         ActionKind::Commit => println!("✅ {}", action.message),
//!     }
//! }
//! ```

mod never_done;
mod coverage;
mod mutation;
mod adversarial;

pub use never_done::{NeverDone, Action, ActionKind};
pub use coverage::{CoverageAnalyzer, CoverageGap, CoverageGapKind};
pub use mutation::{MutationHint, MutationStrategy};
pub use adversarial::{AdversarialGenerator, EdgeCase, EdgeCaseKind};
