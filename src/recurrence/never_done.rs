//! The never-done pattern: always suggest next steps
//!
//! "Tests pass" is not the finish line - it's the starting gate for quality improvement.
//! This module generates actionable next steps even when all tests are green.
//!
//! # Coverage-Driven Actions
//!
//! Monitors coverage metrics and suggests additional tests for uncovered paths.
//! Even at 95% coverage, identifies the 5% that matters most.
//!
//! # Mutation Testing Reminders
//!
//! Passing tests might not catch bugs. Mutation testing verifies that tests
//! actually fail when the code is broken. The never-done system reminds you
//! to mutate your code and verify tests catch it.
//!
//! # Edge Case Generation
//!
//! Prompts the developer to think adversarially: "What input would break this?"
//! Suggests categories: empty, null, max values, concurrent, malicious.
//!
//! # Meta-Review Triggers
//!
//! On structural changes (new public APIs, changed interfaces), suggests
//! stepping back to review the architecture holistically.

use crate::core::VerifyResult;

/// Configuration for never-done behavior
///
/// Controls when and how improvement actions are generated. Set targets
/// for coverage and mutation scores, enable edge case suggestions, and
/// configure meta-review triggers.
#[derive(Debug, Clone)]
pub struct NeverDone {
    /// Target coverage percentage (0.0 to 1.0)
    ///
    /// When coverage is below this, generates tasks to add tests.
    /// Default: 0.95 (95%)
    pub coverage_target: f64,

    /// Target mutation score (0.0 to 1.0)
    ///
    /// Mutation score measures test quality: what % of code mutations
    /// are caught by tests. Default: 0.80 (80%)
    pub mutation_score_target: f64,

    /// Whether to suggest edge cases
    ///
    /// If true, generates prompts asking "what input would break this?"
    /// Default: true
    pub suggest_edge_cases: bool,

    /// Whether to trigger meta-review on structural changes
    ///
    /// If true, suggests holistic architecture review when detecting
    /// new public APIs or changed interfaces. Default: true
    pub meta_review_enabled: bool,
}

impl Default for NeverDone {
    fn default() -> Self {
        Self {
            coverage_target: 0.95,
            mutation_score_target: 0.80,
            suggest_edge_cases: true,
            meta_review_enabled: true,
        }
    }
}

impl NeverDone {
    /// Create a new never-done configuration with defaults
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the coverage target (0.0 to 1.0)
    ///
    /// # Example
    /// ```
    /// use vtr::recurrence::NeverDone;
    /// let config = NeverDone::new().coverage_target(0.98);
    /// ```
    pub fn coverage_target(mut self, target: f64) -> Self {
        self.coverage_target = target.clamp(0.0, 1.0);
        self
    }

    /// Set the mutation score target (0.0 to 1.0)
    pub fn mutation_score_target(mut self, target: f64) -> Self {
        self.mutation_score_target = target.clamp(0.0, 1.0);
        self
    }

    /// Enable or disable edge case suggestions
    pub fn suggest_edge_cases(mut self, enabled: bool) -> Self {
        self.suggest_edge_cases = enabled;
        self
    }

    /// Enable or disable meta-review triggers
    pub fn meta_review_enabled(mut self, enabled: bool) -> Self {
        self.meta_review_enabled = enabled;
        self
    }

    /// Generate improvement actions even when tests pass
    ///
    /// The core of the never-done philosophy. Takes a verify result and
    /// returns actionable next steps, prioritized by importance.
    ///
    /// # Action Priority
    ///
    /// - 0: Ready to commit (quality gates met)
    /// - 1: Review diff (always suggested)
    /// - 2: Coverage gaps (add tests)
    /// - 3: Quality improvements (mutation testing, edge cases)
    ///
    /// Lower priority numbers are more urgent.
    pub fn generate_actions(&self, result: &VerifyResult) -> Vec<Action> {
        let mut actions = vec![];

        // Always suggest review before commit
        // Context: Even passing tests need human review. The diff might reveal
        // unintended changes, poor naming, or missed opportunities for refactoring.
        actions.push(Action {
            kind: ActionKind::Prompt,
            message: "Review diff before commit. Does the code tell the story of its intent?"
                .into(),
            priority: 1,
        });

        // Coverage-based actions
        // VTR philosophy: Coverage is a floor, not a ceiling. Even at 95%,
        // the uncovered 5% might be the most critical paths.
        let coverage = self.extract_coverage(result);
        if coverage < self.coverage_target {
            actions.push(Action {
                kind: ActionKind::Task,
                message: format!(
                    "Coverage at {:.1}%. Target is {:.1}%. Add tests for uncovered paths. \
                     The missing coverage might be error handling or edge cases - the paths that matter most.",
                    coverage * 100.0,
                    self.coverage_target * 100.0
                ),
                priority: 2,
            });
        }

        // Mutation testing reminder
        // Context: Passing tests don't prove they catch bugs. Mutation testing
        // verifies that breaking the code makes tests fail. It's the test for tests.
        actions.push(Action {
            kind: ActionKind::Task,
            message: format!(
                "Run mutation testing to verify tests catch bugs. Target mutation score: {:.1}%. \
                 Break your code deliberately - do the tests scream?",
                self.mutation_score_target * 100.0
            ),
            priority: 3,
        });

        // Edge case suggestions
        // VTR cognition: Think adversarially. What input would an attacker send?
        // What value would expose a race condition? What would make it panic?
        if self.suggest_edge_cases {
            actions.push(Action {
                kind: ActionKind::Prompt,
                message: "What input would break this? Think adversarially:\n  \
                         • Empty/null values\n  \
                         • Boundary conditions (0, -1, MAX, MIN)\n  \
                         • Concurrent access patterns\n  \
                         • Malicious inputs (path traversal, injection, overflow)\n  \
                         • Unicode edge cases (null bytes, zero-width, RTL)"
                    .into(),
                priority: 3,
            });
        }

        // Commit readiness check
        // When all quality gates pass, we're ready - but still prompt for
        // a meaningful commit message that captures the WHY, not the WHAT.
        if result.passed && coverage >= self.coverage_target {
            actions.push(Action {
                kind: ActionKind::Commit,
                message: format!(
                    "✅ Quality gates met (coverage: {:.1}%, tests: pass). Ready to commit.\n\n\
                     Write a commit message that evacuates context:\n  \
                     • WHY was this change needed? (The vision, not the diff)\n  \
                     • WHAT constraints or gotchas did you discover?\n  \
                     • WHAT alternatives did you reject and why?\n\n\
                     Future readers should reconstruct your understanding from the message alone.",
                    coverage * 100.0
                ),
                priority: 0,
            });
        }

        // Sort by priority (lower = more urgent)
        actions.sort_by_key(|a| a.priority);
        actions
    }

    /// Extract coverage metric from verify result
    ///
    /// Searches for a scalar named "coverage" (case-insensitive) and returns
    /// its normalized value (0.0 to 1.0). Returns 0.0 if not found.
    fn extract_coverage(&self, result: &VerifyResult) -> f64 {
        result
            .scalars
            .iter()
            .find(|s| s.name.to_lowercase().contains("coverage"))
            .map(|s| {
                use crate::signals::RewardSignal;
                s.normalized()
            })
            .unwrap_or(0.0)
    }
}

/// An improvement action suggested by the never-done system
///
/// Actions are prioritized (lower number = more urgent) and categorized
/// by kind (prompt vs task vs meta-review).
#[derive(Debug, Clone)]
pub struct Action {
    /// The kind of action
    pub kind: ActionKind,

    /// Human-readable message describing the action
    ///
    /// For prompts: thought-provoking questions
    /// For tasks: concrete next steps with context
    /// For meta-review: architectural concerns
    /// For commit: readiness confirmation + commit message guidance
    pub message: String,

    /// Priority (0 = most urgent)
    ///
    /// - 0: Commit readiness (blocking next work)
    /// - 1: Review reminders (pre-commit)
    /// - 2: Coverage gaps (quality floor)
    /// - 3: Quality improvements (continuous)
    pub priority: u8,
}

/// Kind of improvement action
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionKind {
    /// Display a prompt/reminder to the developer
    ///
    /// Thought-provoking questions that encourage adversarial thinking.
    /// Example: "What input would break this?"
    Prompt,

    /// Execute a concrete task
    ///
    /// Actionable next steps with context about why they matter.
    /// Example: "Add tests for error paths - uncovered code is often error handling"
    Task,

    /// Trigger meta-review of architecture
    ///
    /// Step back and review holistically when structural changes detected.
    /// Example: "New public API added - does it fit the module's coherence?"
    MetaReview,

    /// Ready to commit
    ///
    /// All quality gates passed. Provides commit message guidance that
    /// emphasizes evacuating context (the WHY) into the commit.
    Commit,
}
