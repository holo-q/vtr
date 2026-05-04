//! Mutation testing hooks
//!
//! Passing tests don't prove they catch bugs. Mutation testing verifies
//! test quality by breaking the code deliberately and checking if tests fail.
//!
//! # The Mutation Testing Philosophy
//!
//! Your tests pass. Great! But would they fail if you:
//! - Changed `==` to `!=`?
//! - Removed a bounds check?
//! - Negated a condition?
//! - Returned early from a function?
//!
//! If tests still pass after these mutations, they're not testing the right things.
//! This module suggests mutations to try and helps assess test quality.
//!
//! # Mutation Score
//!
//! Mutation score = (mutations caught by tests) / (total mutations)
//!
//! Target: 80%+. Lower scores indicate tests that pass for the wrong reasons
//! or don't exercise critical code paths.

/// Hints for mutation testing
///
/// Represents a suggested mutation to apply to code, along with
/// context about what it tests and why it matters.
#[derive(Debug, Clone)]
pub struct MutationHint {
    /// The mutation strategy to apply
    pub strategy: MutationStrategy,

    /// Where to apply it (file:line, function name, etc.)
    pub location: String,

    /// Human-readable description with context
    ///
    /// Explains not just "what to mutate" but "what this mutation tests".
    /// Example: "Change == to != to verify test catches inequality bugs"
    pub description: String,
}

impl MutationHint {
    /// Create a new mutation hint
    pub fn new(
        strategy: MutationStrategy,
        location: impl Into<String>,
        description: impl Into<String>,
    ) -> Self {
        Self {
            strategy,
            location: location.into(),
            description: description.into(),
        }
    }
}

/// Mutation strategies
///
/// Each strategy represents a category of deliberate code-breaking changes.
/// When tests fail after applying a mutation, it proves the test is effective.
/// When tests still pass, it reveals a gap in test coverage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MutationStrategy {
    /// Replace operator (+ to -, == to !=, && to ||)
    ///
    /// Tests whether tests verify correct operators. If changing + to -
    /// doesn't break tests, the arithmetic isn't being validated.
    OperatorReplacement,

    /// Remove statement (delete a line of code)
    ///
    /// Tests whether the statement is actually necessary. If deleting it
    /// doesn't break tests, either the code is dead or tests are insufficient.
    StatementDeletion,

    /// Change constant value (0 to 1, "foo" to "bar")
    ///
    /// Tests whether tests verify exact values. If changing a threshold
    /// from 10 to 20 doesn't break tests, the threshold isn't tested.
    ConstantMutation,

    /// Negate condition (if x > 0 → if x <= 0)
    ///
    /// Tests whether both branches are exercised. If negating a condition
    /// doesn't break tests, one branch is probably untested.
    ConditionNegation,

    /// Return early (add early return before real logic)
    ///
    /// Tests whether code after the return is actually executed and tested.
    /// If returning early doesn't break tests, downstream logic is untested.
    EarlyReturn,

    /// Remove bounds check (x.get(i) → x[i], skip validation)
    ///
    /// Tests whether edge cases are validated. If removing bounds checks
    /// doesn't break tests, edge cases (empty, overflow) aren't tested.
    BoundsRemoval,
}

impl MutationStrategy {
    /// Generate mutation hints for a code region
    ///
    /// Analyzes a code snippet and suggests relevant mutations to try.
    /// This is a lightweight heuristic scan - not a full parser, just
    /// pattern matching on common constructs.
    ///
    /// # Example
    ///
    /// ```
    /// use vtr::recurrence::MutationStrategy;
    ///
    /// let code = r#"
    ///     if x == y {
    ///         return Ok(compute(x));
    ///     }
    /// "#;
    ///
    /// let hints = MutationStrategy::suggest_mutations(code);
    /// for hint in hints {
    ///     println!("{}: {}", hint.strategy.name(), hint.description);
    /// }
    /// ```
    pub fn suggest_mutations(code_snippet: &str) -> Vec<MutationHint> {
        let mut hints = vec![];

        // Operator mutations
        // Context: Changing == to != or + to - tests whether the operator
        // itself is verified by tests, not just that "some condition" exists.
        if code_snippet.contains("==") {
            hints.push(MutationHint::new(
                Self::OperatorReplacement,
                "comparison",
                "Change == to != to verify test catches inequality. \
                 Does your test actually check the values are equal, or just that it doesn't crash?",
            ));
        }

        if code_snippet.contains("!=") {
            hints.push(MutationHint::new(
                Self::OperatorReplacement,
                "comparison",
                "Change != to == to verify test checks inequality",
            ));
        }

        if code_snippet.contains('+') || code_snippet.contains('-') {
            hints.push(MutationHint::new(
                Self::OperatorReplacement,
                "arithmetic",
                "Swap + and - to verify arithmetic is tested. \
                 Tests that pass regardless of operator are testing the wrong thing.",
            ));
        }

        if code_snippet.contains("&&") || code_snippet.contains("||") {
            hints.push(MutationHint::new(
                Self::OperatorReplacement,
                "logical operator",
                "Swap && and || to verify boolean logic. \
                 Both operators should lead to different test outcomes.",
            ));
        }

        // Condition negation
        // Context: Negating conditions tests whether both branches are covered.
        // If flipping `if x > 0` to `if x <= 0` doesn't break tests, one branch is untested.
        if code_snippet.contains("if ") {
            hints.push(MutationHint::new(
                Self::ConditionNegation,
                "condition",
                "Negate condition to verify both branches tested. \
                 If negating doesn't break tests, one path is untested (often the error path).",
            ));
        }

        if code_snippet.contains("match ") {
            hints.push(MutationHint::new(
                Self::ConditionNegation,
                "match arm",
                "Swap match arms to verify all cases tested. \
                 Untested arms often handle errors or edge cases.",
            ));
        }

        // Early return
        // Context: Adding an early return tests whether downstream code is reached.
        // If tests pass with an early return, the code after it is untested.
        if code_snippet.contains("return ") {
            hints.push(MutationHint::new(
                Self::EarlyReturn,
                "return",
                "Add early return to verify code after return is tested. \
                 If tests pass with early return, downstream logic is dead code or untested.",
            ));
        }

        // Bounds removal
        // Context: Removing bounds checks tests edge case handling.
        // If removing validation doesn't break tests, edge cases aren't tested.
        if code_snippet.contains(".get(") || code_snippet.contains(".checked_") {
            hints.push(MutationHint::new(
                Self::BoundsRemoval,
                "bounds check",
                "Replace safe accessor with unchecked to verify edge cases tested. \
                 If tests pass without bounds checks, empty/overflow cases are untested.",
            ));
        }

        if code_snippet.contains("if ")
            && (code_snippet.contains(".len()") || code_snippet.contains(".is_empty()"))
        {
            hints.push(MutationHint::new(
                Self::BoundsRemoval,
                "length validation",
                "Remove length check to verify empty input is tested. \
                 Empty collections are a common failure mode.",
            ));
        }

        // Constant mutation
        // Context: Changing constants tests whether their exact values matter.
        // If changing a timeout from 30 to 60 doesn't break tests, the timeout isn't validated.
        if code_snippet.chars().any(|c| c.is_ascii_digit()) {
            hints.push(MutationHint::new(
                Self::ConstantMutation,
                "numeric constant",
                "Change numeric constant to verify value is tested. \
                 If changing thresholds/limits doesn't break tests, they're magic numbers.",
            ));
        }

        if code_snippet.contains('"') {
            hints.push(MutationHint::new(
                Self::ConstantMutation,
                "string constant",
                "Mutate string constant to verify exact value is tested. \
                 If changing error messages doesn't break tests, they're not validated.",
            ));
        }

        // Statement deletion
        // Context: Deleting statements tests necessity. If removing a line
        // doesn't break tests, it's either dead code or insufficiently tested.
        if code_snippet.lines().count() > 5 {
            hints.push(MutationHint::new(
                Self::StatementDeletion,
                "statement",
                "Delete statements one by one to verify necessity. \
                 Code that can be deleted without test failures is dead code or untested side effects.",
            ));
        }

        hints
    }

    /// Get the human-readable name of this strategy
    pub fn name(&self) -> &'static str {
        match self {
            Self::OperatorReplacement => "Operator Replacement",
            Self::StatementDeletion => "Statement Deletion",
            Self::ConstantMutation => "Constant Mutation",
            Self::ConditionNegation => "Condition Negation",
            Self::EarlyReturn => "Early Return",
            Self::BoundsRemoval => "Bounds Removal",
        }
    }

    /// Get a description of what this strategy tests
    pub fn tests_for(&self) -> &'static str {
        match self {
            Self::OperatorReplacement => "Verifies correct operators (==, +, &&) are tested",
            Self::StatementDeletion => "Verifies each statement is necessary and tested",
            Self::ConstantMutation => "Verifies exact constant values are validated",
            Self::ConditionNegation => "Verifies both branches of conditions are covered",
            Self::EarlyReturn => "Verifies code execution reaches all statements",
            Self::BoundsRemoval => "Verifies edge cases and bounds are tested",
        }
    }
}

impl std::fmt::Display for MutationStrategy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.name())
    }
}
