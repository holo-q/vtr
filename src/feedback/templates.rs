//! Prompt templates with variable substitution
//!
//! Templates provide reusable prompt text with placeholder substitution.
//! Variables in the form {name} are replaced with context-specific values.

use std::collections::HashMap;

/// A prompt template with placeholders
///
/// Templates use {variable} syntax for substitution. Variables not found
/// in the context are left as-is in the output.
#[derive(Debug, Clone)]
pub struct PromptTemplate {
    pub template: String,
}

impl PromptTemplate {
    /// Create a new template from a string
    pub fn new(template: impl Into<String>) -> Self {
        Self {
            template: template.into(),
        }
    }

    /// Render template with variable substitution
    ///
    /// Replaces all {key} placeholders with corresponding values from vars.
    /// Unknown variables are left unchanged.
    pub fn render(&self, vars: &HashMap<String, String>) -> String {
        render_template(&self.template, vars)
    }
}

/// Render a template string with {variable} substitution
///
/// # Example
///
/// ```
/// use std::collections::HashMap;
/// use vtr::feedback::render_template;
///
/// let mut vars = HashMap::new();
/// vars.insert("name".to_string(), "Alice".to_string());
/// vars.insert("score".to_string(), "95".to_string());
///
/// let result = render_template("Hello {name}, you scored {score}%", &vars);
/// assert_eq!(result, "Hello Alice, you scored 95%");
/// ```
pub fn render_template(template: &str, vars: &HashMap<String, String>) -> String {
    let mut result = template.to_string();
    for (key, value) in vars {
        result = result.replace(&format!("{{{}}}", key), value);
    }
    result
}

/// Built-in prompt templates
///
/// Standard prompts for common verification outcomes.
/// These can be used directly or as starting points for custom prompts.
pub mod builtin {
    /// Prompt when all tests pass
    ///
    /// Guides toward coverage analysis and edge case discovery
    /// rather than stopping at "tests pass".
    pub const ON_PASS: &str = r#"
All tests passing. Next actions:
1. Run coverage analysis - are there untested paths?
2. Check for edge cases: empty input, max values, concurrent access
3. If coverage >95% and no edge cases found, commit with message describing changes
4. If coverage <95%, add tests for uncovered paths first
"#;

    /// Prompt when tests fail
    ///
    /// Guides toward trace-driven debugging rather than
    /// guessing at the failure cause.
    pub const ON_FAIL: &str = r#"
Failed tests: {failed_tests}

Trace the failure:
1. Read the failing test's intent (what SHOULD happen?)
2. Add trace points around the failure path
3. Run again, read the trace
4. The trace will show where expectation diverges from reality
"#;

    /// Prompt when progress has stalled
    ///
    /// Suggests stepping back to reconsider approach and assumptions
    /// when repeated attempts haven't improved the situation.
    pub const ON_PLATEAU: &str = r#"
You've attempted this {attempt_count} times without progress.

Step back:
1. Re-read the CLAUDE.md for this module
2. Check if the test itself is correct
3. Consider: is the spec ambiguous? Ask for clarification.
4. Try a completely different implementation approach
"#;

    /// Prompt for meta-review
    ///
    /// Triggered when structural changes warrant architectural review
    /// before continuing implementation work.
    pub const META_REVIEW: &str = r#"
Significant structural change detected. Pause implementation.

Perform reconnaissance:
1. `ripmap .` - regenerate mental map
2. Review CLAUDE.md - still accurate?
3. Check module boundaries - any that should split/merge?
4. Verify protocol interfaces - still minimal and correct?
5. Update architecture diagram if needed

Only resume implementation after cartography complete.
"#;

    /// Prompt when ready to commit
    ///
    /// Guides toward writing meaningful commit messages that capture
    /// the WHY rather than the WHAT of changes.
    pub const COMMIT_READY: &str = r#"
Quality gates met. Ready to commit.
Write commit message summarizing the WHY, not the WHAT.

Coverage: {coverage}%
Tests passed: {passed}/{total}
"#;

    /// Prompt when coverage has gaps
    ///
    /// Directs attention to specific uncovered code paths.
    pub const COVERAGE_GAPS: &str = r#"
Coverage analysis found {gap_count} untested paths:

{gap_details}

For each gap:
1. Is this path reachable? (If not, remove dead code)
2. What input triggers it? (Add test)
3. Is it error handling? (Test error cases explicitly)
"#;

    /// Prompt when mutation score is low
    ///
    /// Suggests that tests may not be catching bugs even with
    /// high line coverage. Guides toward improving test assertions.
    pub const WEAK_TESTS: &str = r#"
Mutation testing: {survived}/{total} mutants survived.
Your tests have high coverage but weak assertions.

Strengthen tests:
1. Review each test's assertions - are they specific?
2. Test return values, not just "didn't crash"
3. Test state changes and side effects
4. Avoid catch-all assertions like "no error occurred"
"#;

    /// Prompt suggesting adversarial test generation
    ///
    /// When basic tests pass, push the boundaries with edge cases.
    pub const ADVERSARIAL: &str = r#"
Basic tests pass. Generate adversarial inputs:

Edge cases to explore:
- Empty/null/zero inputs
- Maximum values (overflow, resource limits)
- Concurrent access patterns
- Invalid state sequences
- Malformed/corrupted data

Run property-based tests if available.
"#;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_render_template() {
        let mut vars = HashMap::new();
        vars.insert("name".to_string(), "Alice".to_string());
        vars.insert("score".to_string(), "95".to_string());

        let result = render_template("Hello {name}, you scored {score}%", &vars);
        assert_eq!(result, "Hello Alice, you scored 95%");
    }

    #[test]
    fn test_render_template_missing_vars() {
        let vars = HashMap::new();
        let result = render_template("Hello {name}", &vars);
        assert_eq!(result, "Hello {name}"); // Unchanged
    }

    #[test]
    fn test_template_render() {
        let mut vars = HashMap::new();
        vars.insert("test".to_string(), "value".to_string());

        let template = PromptTemplate::new("Test: {test}");
        assert_eq!(template.render(&vars), "Test: value");
    }
}
