//! Prompt generation - turning VTR results into Claude prompts
//!
//! Prompters analyze verification results and generate prompts for Claude.
//! Different prompters fire on different conditions:
//! - OnPassPrompter: Fires when verification succeeds
//! - OnFailPrompter: Fires when verification fails
//! - OnPlateauPrompter: Fires when stuck (no progress after N attempts)

use super::verifier::VerifyResult;

/// Context for prompt generation
///
/// Contains the current result plus historical context for detecting patterns
/// like plateaus, oscillations, or gradual improvement.
pub struct PromptContext {
    /// Current verification result
    pub result: VerifyResult,

    /// Historical results (most recent first)
    pub history: Vec<VerifyResult>,

    /// Number of attempts so far
    pub attempt_count: u32,

    /// Module/test path being verified
    pub module_path: String,
}

impl PromptContext {
    /// Create a new prompt context
    pub fn new(result: VerifyResult, module_path: impl Into<String>) -> Self {
        Self {
            result,
            history: Vec::new(),
            attempt_count: 1,
            module_path: module_path.into(),
        }
    }

    /// Builder: Set history
    pub fn with_history(mut self, history: Vec<VerifyResult>) -> Self {
        self.history = history;
        self
    }

    /// Builder: Set attempt count
    pub fn with_attempt_count(mut self, count: u32) -> Self {
        self.attempt_count = count;
        self
    }

    /// Check if we're on a plateau (no improvement in last N results)
    pub fn is_plateau(&self, threshold: u32) -> bool {
        if self.history.len() < threshold as usize {
            return false;
        }

        // Check if last N results have same pass/fail status
        let recent = &self.history[..threshold.min(self.history.len() as u32) as usize];
        let first_passed = recent[0].passed;
        recent.iter().all(|r| r.passed == first_passed)
    }

    /// Get the most recent N results (including current)
    pub fn recent_results(&self, n: usize) -> Vec<&VerifyResult> {
        std::iter::once(&self.result)
            .chain(self.history.iter().take(n.saturating_sub(1)))
            .collect()
    }
}

/// Trait for prompt generators
///
/// Implementors examine PromptContext and optionally generate a prompt string.
/// Returning None means "no prompt for this condition".
pub trait Prompter: Send + Sync {
    /// Generate a prompt given the context, or None if not applicable
    fn generate(&self, ctx: &PromptContext) -> Option<String>;
}

/// Prompter that fires on verification pass
///
/// Template variables:
/// - {module}: module_path
/// - {attempt}: attempt_count
pub struct OnPassPrompter {
    /// Template string with {module}, {attempt} placeholders
    pub template: String,
}

impl OnPassPrompter {
    /// Create a new pass prompter with template
    pub fn new(template: impl Into<String>) -> Self {
        Self {
            template: template.into(),
        }
    }
}

impl Prompter for OnPassPrompter {
    fn generate(&self, ctx: &PromptContext) -> Option<String> {
        if !ctx.result.passed {
            return None;
        }

        Some(
            self.template
                .replace("{module}", &ctx.module_path)
                .replace("{attempt}", &ctx.attempt_count.to_string()),
        )
    }
}

/// Prompter that fires on verification failure
///
/// Template variables:
/// - {module}: module_path
/// - {attempt}: attempt_count
/// - {reason}: binary signal failure reason
pub struct OnFailPrompter {
    /// Template string with placeholders
    pub template: String,
}

impl OnFailPrompter {
    /// Create a new fail prompter with template
    pub fn new(template: impl Into<String>) -> Self {
        Self {
            template: template.into(),
        }
    }
}

impl Prompter for OnFailPrompter {
    fn generate(&self, ctx: &PromptContext) -> Option<String> {
        if ctx.result.passed {
            return None;
        }

        let reason = ctx.result.reason().unwrap_or("unknown");

        Some(
            self.template
                .replace("{module}", &ctx.module_path)
                .replace("{attempt}", &ctx.attempt_count.to_string())
                .replace("{reason}", reason),
        )
    }
}

/// Prompter that fires when stuck on a plateau
///
/// Template variables:
/// - {module}: module_path
/// - {attempt}: attempt_count
/// - {threshold}: plateau threshold
pub struct OnPlateauPrompter {
    /// Number of identical results to consider a plateau
    pub threshold: u32,

    /// Template string with placeholders
    pub template: String,
}

impl OnPlateauPrompter {
    /// Create a new plateau prompter
    pub fn new(threshold: u32, template: impl Into<String>) -> Self {
        Self {
            threshold,
            template: template.into(),
        }
    }
}

impl Prompter for OnPlateauPrompter {
    fn generate(&self, ctx: &PromptContext) -> Option<String> {
        if !ctx.is_plateau(self.threshold) {
            return None;
        }

        Some(
            self.template
                .replace("{module}", &ctx.module_path)
                .replace("{attempt}", &ctx.attempt_count.to_string())
                .replace("{threshold}", &self.threshold.to_string()),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn on_pass_prompter() {
        let prompter = OnPassPrompter::new("SUCCESS: {module} passed in {attempt} attempts");
        let ctx = PromptContext::new(VerifyResult::pass(), "test::window");

        let prompt = prompter.generate(&ctx);
        assert!(prompt.is_some());
        assert!(prompt.unwrap().contains("test::window"));
    }

    #[test]
    fn on_fail_prompter() {
        let prompter = OnFailPrompter::new("FAILED: {module} - {reason}");
        let ctx = PromptContext::new(VerifyResult::fail("timeout"), "test::spawn");

        let prompt = prompter.generate(&ctx);
        assert!(prompt.is_some());
        assert!(prompt.unwrap().contains("timeout"));
    }

    #[test]
    fn on_plateau_prompter() {
        let prompter =
            OnPlateauPrompter::new(3, "STUCK: {module} plateaued after {threshold} attempts");

        let mut ctx = PromptContext::new(VerifyResult::fail("err"), "test::focus");
        ctx.history = vec![
            VerifyResult::fail("err"),
            VerifyResult::fail("err"),
            VerifyResult::fail("err"),
        ];

        let prompt = prompter.generate(&ctx);
        assert!(prompt.is_some());
        assert!(prompt.unwrap().contains("plateaued"));
    }

    #[test]
    fn prompt_context_is_plateau() {
        let mut ctx = PromptContext::new(VerifyResult::pass(), "test");
        ctx.history = vec![
            VerifyResult::pass(),
            VerifyResult::pass(),
            VerifyResult::pass(),
        ];

        assert!(ctx.is_plateau(3));
        assert!(!ctx.is_plateau(5)); // Not enough history
    }
}
