//! Coverage gap analysis
//!
//! Coverage metrics tell you what code runs, but not which gaps matter most.
//! This module identifies coverage gaps and categorizes them by severity.
//!
//! # Not All Gaps Are Equal
//!
//! 95% coverage sounds good, but the missing 5% could be:
//! - Error handling paths (critical!)
//! - Edge case validation (security-relevant!)
//! - Defensive assertions (crash prevention!)
//! - Unreachable code (delete it!)
//!
//! This analyzer helps prioritize which gaps to fill first.

/// Analyzes test coverage and identifies gaps
///
/// Takes raw coverage metrics (percentage and uncovered paths) and
/// categorizes them by type. Helps answer: "Which missing tests matter most?"
#[derive(Debug, Clone)]
pub struct CoverageAnalyzer {
    /// Minimum coverage threshold (0.0 to 1.0)
    ///
    /// When overall coverage drops below this, generates a BelowThreshold gap.
    /// Default: 0.95 (95%)
    pub threshold: f64,
}

impl CoverageAnalyzer {
    /// Create a new analyzer with the given threshold
    ///
    /// # Example
    /// ```
    /// use vtr::recurrence::CoverageAnalyzer;
    /// let analyzer = CoverageAnalyzer::new(0.95);
    /// ```
    pub fn new(threshold: f64) -> Self {
        Self {
            threshold: threshold.clamp(0.0, 1.0),
        }
    }

    /// Analyze coverage and return gaps
    ///
    /// Takes the overall coverage percentage and a list of uncovered code paths,
    /// returns structured gap information with actionable context.
    ///
    /// # Arguments
    ///
    /// * `coverage` - Overall coverage (0.0 to 1.0)
    /// * `uncovered_paths` - List of uncovered file:line or function paths
    ///
    /// # Example
    ///
    /// ```
    /// use vtr::recurrence::CoverageAnalyzer;
    ///
    /// let analyzer = CoverageAnalyzer::new(0.95);
    /// let gaps = analyzer.analyze(0.92, &[
    ///     "src/auth.rs:45".into(),
    ///     "src/parse.rs:validate_input".into(),
    /// ]);
    ///
    /// for gap in gaps {
    ///     println!("{}", gap.message);
    /// }
    /// ```
    pub fn analyze(&self, coverage: f64, uncovered_paths: &[String]) -> Vec<CoverageGap> {
        let mut gaps = vec![];

        // Overall threshold check
        // Context: Below-threshold coverage suggests systematic under-testing.
        // This is a code smell - either tests are missing or threshold is wrong.
        if coverage < self.threshold {
            gaps.push(CoverageGap {
                kind: CoverageGapKind::BelowThreshold,
                message: format!(
                    "Coverage {:.1}% below threshold {:.1}%. \
                     Systematic under-testing detected. Are error paths tested?",
                    coverage * 100.0,
                    self.threshold * 100.0
                ),
                paths: uncovered_paths.to_vec(),
            });
        }

        // Individual path analysis
        // Each uncovered path gets categorized. Future enhancement: parse
        // the path to detect error handling (Result, panic, unwrap) or
        // validation (if, match, assert) to prioritize.
        for path in uncovered_paths {
            gaps.push(CoverageGap {
                kind: self.categorize_path(path),
                message: format!(
                    "Uncovered: {} - {}",
                    path,
                    self.suggest_priority(path)
                ),
                paths: vec![path.clone()],
            });
        }

        gaps
    }

    /// Categorize an uncovered path by analyzing its name/location
    ///
    /// Heuristics to detect path importance:
    /// - Contains "error", "panic", "unwrap" → likely error handling
    /// - Contains "validate", "check", "assert" → likely validation
    /// - Contains "branch" → likely conditional logic
    fn categorize_path(&self, path: &str) -> CoverageGapKind {
        let lower = path.to_lowercase();

        if lower.contains("error") || lower.contains("panic") || lower.contains("unwrap") {
            // Error handling paths are critical - they're what keeps the system
            // from crashing on bad input. Uncovered error paths = untested failure modes.
            CoverageGapKind::UncoveredPath
        } else if lower.contains("branch") || lower.contains("match") {
            CoverageGapKind::UncoveredBranch
        } else if lower.contains("fn ") || lower.contains("function") {
            CoverageGapKind::UncoveredFunction
        } else {
            CoverageGapKind::UncoveredPath
        }
    }

    /// Suggest priority/context for an uncovered path
    ///
    /// Provides human-readable guidance about why this gap matters.
    fn suggest_priority(&self, path: &str) -> &'static str {
        let lower = path.to_lowercase();

        if lower.contains("error") || lower.contains("panic") {
            "HIGH PRIORITY: Error paths untested = crash risk"
        } else if lower.contains("validate") || lower.contains("check") {
            "HIGH PRIORITY: Validation untested = security risk"
        } else if lower.contains("assert") || lower.contains("expect") {
            "MEDIUM PRIORITY: Defensive code untested"
        } else if lower.contains("unreachable") || lower.contains("todo") {
            "LOW PRIORITY: Marker code (consider removing)"
        } else {
            "Review needed: Understand why this path isn't exercised"
        }
    }
}

impl Default for CoverageAnalyzer {
    fn default() -> Self {
        Self::new(0.95)
    }
}

/// A coverage gap with context and priority
///
/// Represents a specific area of uncovered code with metadata about
/// why it matters and what to do about it.
#[derive(Debug, Clone)]
pub struct CoverageGap {
    /// The kind of gap (threshold, path, branch, function)
    pub kind: CoverageGapKind,

    /// Human-readable message with context
    ///
    /// Includes not just "what's uncovered" but "why it matters" and
    /// "what to do about it". Evacuates the reasoning into the gap itself.
    pub message: String,

    /// Specific paths involved
    ///
    /// File:line references or function names. Can be multiple paths
    /// for BelowThreshold gaps that affect the whole codebase.
    pub paths: Vec<String>,
}

/// Kind of coverage gap
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoverageGapKind {
    /// Overall coverage below threshold
    ///
    /// Indicates systematic under-testing. Not just a few missed paths,
    /// but a pattern of insufficient test coverage across the codebase.
    BelowThreshold,

    /// Specific code path not executed
    ///
    /// A concrete line or block that never runs during tests. Could be
    /// error handling, edge case logic, or unreachable code.
    UncoveredPath,

    /// Branch not taken
    ///
    /// One side of an if/match not exercised. Often reveals missing tests
    /// for the "unhappy path" (errors, edge cases, boundary conditions).
    UncoveredBranch,

    /// Entire function never called
    ///
    /// Either the function is unused (delete it!) or it's missing integration
    /// tests. Public functions should definitely have coverage.
    UncoveredFunction,
}

impl CoverageGapKind {
    /// Get priority level (0 = highest)
    ///
    /// Helps sort gaps by urgency. Error paths and validations are
    /// highest priority because they affect correctness and security.
    pub fn priority(&self) -> u8 {
        match self {
            Self::BelowThreshold => 0,     // Systematic issue
            Self::UncoveredFunction => 1,  // Entire function untested
            Self::UncoveredBranch => 2,    // Logic path untested
            Self::UncoveredPath => 3,      // Specific line untested
        }
    }
}
