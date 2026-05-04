//! Contextual prompting for AI guidance
//!
//! Prompts are generated based on test results to guide AI improvement.
//! They turn test outcomes into actionable instructions.
//!
//! # Philosophy
//!
//! The prompts system translates verification results into concrete next steps.
//! Rather than just reporting "test failed" or "coverage low", it provides
//! actionable guidance: "add trace points here", "review this module's intent",
//! "run coverage analysis on X".
//!
//! # Trigger-Based Architecture
//!
//! Prompts are triggered by conditions in the verification results:
//! - Meta-review when structural changes exceed thresholds
//! - Plateau detection when progress stalls
//! - Coverage prompts when gaps appear
//! - Resource alerts when memory/complexity spikes
//!
//! # Template System
//!
//! Prompts use templates with variable substitution to create contextual,
//! specific guidance. Templates can reference test results, history, and
//! project-specific metadata.

mod prompter;
mod templates;
mod triggers;

pub use prompter::MetaReviewPrompter;
pub use templates::{render_template, PromptTemplate};
pub use triggers::{Trigger, TriggerContext};
