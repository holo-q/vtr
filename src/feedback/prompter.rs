//! Meta-review prompter for structural changes
//!
//! The meta-review prompter monitors for significant structural changes
//! that warrant pausing implementation to review architecture and approach.
//! This prevents "code debt" accumulation from unchecked iteration.

use super::templates::{builtin, PromptTemplate};
use super::triggers::{Trigger, TriggerContext};
use std::collections::HashMap;

/// Context for prompt generation
///
/// This will be defined in the core module. We define a minimal
/// version here for this module's implementation. The actual type
/// will be unified when core is integrated.
#[derive(Debug, Clone)]
pub struct PromptContext {
    /// Current verification result
    pub result: VerifyResult,
    /// Historical results for trend analysis
    pub history: Vec<VerifyResult>,
}

/// Verification result
///
/// Minimal definition for prompts module. The canonical version
/// will come from core module.
#[derive(Debug, Clone, Default)]
pub struct VerifyResult {
    /// Whether verification passed
    pub passed: bool,
    /// Scalar reward signals
    pub scalars: Vec<ScalarSignal>,
}

/// Scalar signal
///
/// Minimal definition referencing the signals module.
/// Once core is integrated, this can use crate::signals::ScalarSignal.
#[derive(Debug, Clone)]
pub struct ScalarSignal {
    pub name: String,
    pub value: f64,
}

// TODO merge Prompter down into MetaReviewPrompter, it's a redundant abstraction

/// Trait for generating prompts based on verification results
///
/// Prompters analyze verification context and generate actionable
/// guidance when specific conditions are met.
pub trait Prompter {
    /// Generate a prompt if conditions are met
    ///
    /// Returns Some(prompt) when the prompter's conditions trigger,
    /// None otherwise.
    fn generate(&self, ctx: &PromptContext) -> Option<String>;
}

/// Prompter that triggers on significant structural changes
///
/// Monitors for changes that suggest the need for architectural review:
/// - Large numbers of files changed
/// - New modules created
/// - Test count explosion
/// - Progress plateaus
/// - Coverage regressions
/// - Resource usage spikes
///
/// # Example
///
/// ```text
/// use vtr::prompts::MetaReviewPrompter;
/// use vtr::prompts::triggers::MetaTrigger;
///
/// let prompter = MetaReviewPrompter::new()
///     .with_trigger(MetaTrigger::FilesChanged(5))
///     .with_trigger(MetaTrigger::NewModuleCreated);
///
/// if let Some(prompt) = prompter.generate(&ctx) {
///     println!("Meta-review needed:\n{}", prompt);
/// }
/// ```
pub struct MetaReviewPrompter {
    /// Triggers that activate this prompter
    pub triggers: Vec<Trigger>,
    /// Template for the generated prompt
    pub template: PromptTemplate,
}

impl MetaReviewPrompter {
    /// Create a new meta-review prompter with default triggers
    ///
    /// Default triggers:
    /// - 5+ files changed
    /// - New module created
    /// - Test count doubled
    pub fn new() -> Self {
        Self {
            triggers: vec![
                Trigger::FilesChanged(5),
                Trigger::NewModuleCreated,
                Trigger::TestCountDoubled,
            ],
            template: PromptTemplate::new(builtin::META_REVIEW),
        }
    }

    /// Add a trigger condition
    pub fn with_trigger(mut self, trigger: Trigger) -> Self {
        self.triggers.push(trigger);
        self
    }

    /// Set a custom template
    pub fn with_template(mut self, template: impl Into<String>) -> Self {
        self.template = PromptTemplate::new(template);
        self
    }

    /// Convert PromptContext to TriggerContext
    ///
    /// Extracts relevant metrics from the verification result and history
    /// to populate the trigger evaluation context.
    fn to_trigger_context(&self, ctx: &PromptContext) -> TriggerContext {
        TriggerContext {
            files_changed: 0, // Would come from git diff in full implementation
            new_modules: 0,   // Would need tracking across invocations
            test_count: ctx.result.scalars.len(),
            baseline_test_count: ctx.history.first().map(|h| h.scalars.len()).unwrap_or(0),
            plateau_count: self.calculate_plateau(&ctx.history),
            coverage: self.extract_coverage(ctx),
            memory_bytes: self.extract_memory(ctx),
            complexity_delta: self.extract_complexity_delta(ctx),
        }
    }

    /// Calculate number of consecutive results with same pass/fail status
    ///
    /// This detects when the AI is stuck - repeatedly getting the same
    /// outcome without making progress. Returns the count of consecutive
    /// identical outcomes from the start.
    fn calculate_plateau(&self, history: &[VerifyResult]) -> u32 {
        if history.is_empty() {
            return 0;
        }

        let first_passed = history[0].passed;
        let mut count = 1u32; // Start at 1, counting the first element

        for result in history.iter().skip(1) {
            if result.passed == first_passed {
                count += 1;
            } else {
                break;
            }
        }

        count
    }

    /// Extract coverage metric from result
    ///
    /// Looks for a scalar signal with "coverage" in the name.
    /// Returns 0.0 if not found.
    fn extract_coverage(&self, ctx: &PromptContext) -> f64 {
        ctx.result
            .scalars
            .iter()
            .find(|s| s.name.to_lowercase().contains("coverage"))
            .map(|s| s.value)
            .unwrap_or(0.0)
    }

    /// Extract memory usage from result
    ///
    /// Looks for a scalar signal with "memory" or "bytes" in the name.
    fn extract_memory(&self, ctx: &PromptContext) -> usize {
        ctx.result
            .scalars
            .iter()
            .find(|s| {
                let name = s.name.to_lowercase();
                name.contains("memory") || name.contains("bytes")
            })
            .map(|s| s.value as usize)
            .unwrap_or(0)
    }

    /// Calculate complexity delta from history
    ///
    /// Compares current complexity to baseline (first historical result).
    fn extract_complexity_delta(&self, ctx: &PromptContext) -> f64 {
        let current_complexity = ctx
            .result
            .scalars
            .iter()
            .find(|s| s.name.to_lowercase().contains("complexity"))
            .map(|s| s.value)
            .unwrap_or(0.0);

        let baseline_complexity = ctx
            .history
            .first()
            .and_then(|h| {
                h.scalars
                    .iter()
                    .find(|s| s.name.to_lowercase().contains("complexity"))
                    .map(|s| s.value)
            })
            .unwrap_or(0.0);

        current_complexity - baseline_complexity
    }
}

impl Default for MetaReviewPrompter {
    fn default() -> Self {
        Self::new()
    }
}

impl Prompter for MetaReviewPrompter {
    fn generate(&self, ctx: &PromptContext) -> Option<String> {
        let trigger_ctx = self.to_trigger_context(ctx);

        // Check if any trigger condition is met
        for trigger in &self.triggers {
            if trigger.is_triggered(&trigger_ctx) {
                // Render template with context variables
                let mut vars = HashMap::new();
                vars.insert(
                    "files_changed".to_string(),
                    trigger_ctx.files_changed.to_string(),
                );
                vars.insert(
                    "new_modules".to_string(),
                    trigger_ctx.new_modules.to_string(),
                );
                vars.insert(
                    "coverage".to_string(),
                    format!("{:.1}", trigger_ctx.coverage * 100.0),
                );
                vars.insert(
                    "plateau_count".to_string(),
                    trigger_ctx.plateau_count.to_string(),
                );

                return Some(self.template.render(&vars));
            }
        }

        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_plateau_calculation() {
        let prompter = MetaReviewPrompter::new();

        // Minimal plateau - alternating pass/fail (only first counts)
        let history = vec![
            VerifyResult {
                passed: false,
                scalars: vec![],
            },
            VerifyResult {
                passed: true,
                scalars: vec![],
            },
            VerifyResult {
                passed: false,
                scalars: vec![],
            },
        ];
        assert_eq!(prompter.calculate_plateau(&history), 1);

        // Plateau of 3 - three consecutive passes
        let history = vec![
            VerifyResult {
                passed: true,
                scalars: vec![],
            },
            VerifyResult {
                passed: true,
                scalars: vec![],
            },
            VerifyResult {
                passed: true,
                scalars: vec![],
            },
        ];
        assert_eq!(prompter.calculate_plateau(&history), 3);
    }

    #[test]
    fn test_coverage_extraction() {
        let prompter = MetaReviewPrompter::new();
        let ctx = PromptContext {
            result: VerifyResult {
                passed: true,
                scalars: vec![
                    ScalarSignal {
                        name: "coverage".to_string(),
                        value: 0.85,
                    },
                    ScalarSignal {
                        name: "performance".to_string(),
                        value: 100.0,
                    },
                ],
            },
            history: vec![],
        };

        assert_eq!(prompter.extract_coverage(&ctx), 0.85);
    }

    #[test]
    fn test_trigger_on_plateau() {
        let prompter =
            MetaReviewPrompter::new().with_trigger(Trigger::RewardPlateau { attempts: 3 });

        let ctx = PromptContext {
            result: VerifyResult {
                passed: false,
                scalars: vec![],
            },
            history: vec![
                VerifyResult {
                    passed: false,
                    scalars: vec![],
                },
                VerifyResult {
                    passed: false,
                    scalars: vec![],
                },
                VerifyResult {
                    passed: false,
                    scalars: vec![],
                },
            ],
        };

        assert!(prompter.generate(&ctx).is_some());
    }
}
