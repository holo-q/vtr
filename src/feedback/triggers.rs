//! Trigger conditions for feedback prompts
//!
//! Triggers define when specific prompts should be generated.
//! They evaluate the verification context to detect conditions
//! that warrant special guidance or meta-review.

/// Conditions that trigger meta-review or special prompts
///
/// These represent significant events or thresholds that suggest
/// the AI should step back and reconsider the approach.
#[derive(Debug, Clone)]
pub enum Trigger {
    /// Number of files changed exceeds threshold
    ///
    /// Large-scale changes require architectural review to ensure
    /// the changes maintain coherent module boundaries and don't
    /// introduce coupling or duplication.
    FilesChanged(usize),

    /// A new module was created
    ///
    /// New modules should be reviewed for:
    /// - Clear single responsibility
    /// - Minimal interfaces
    /// - Proper documentation
    /// - Integration with existing architecture
    NewModuleCreated,

    /// Test count doubled since baseline
    ///
    /// Explosive test growth may indicate:
    /// - Testing implementation details instead of behaviors
    /// - Missing abstraction in the code under test
    /// - Lack of test factoring/parameterization
    TestCountDoubled,

    /// Reward score plateaued for N attempts
    ///
    /// When progress stalls, it's time to:
    /// - Re-read specs and requirements
    /// - Question assumptions
    /// - Try a completely different approach
    /// - Ask for clarification on ambiguities
    RewardPlateau { attempts: u32 },

    /// Coverage dropped below threshold
    ///
    /// Regression in coverage suggests:
    /// - Dead code introduced
    /// - Tests removed without reason
    /// - New code paths not tested
    CoverageDropped { threshold: f64 },

    /// Memory usage exceeded threshold
    ///
    /// Memory spikes warrant investigation:
    /// - Leaks introduced
    /// - Inefficient data structures
    /// - Missing cleanup/drop implementations
    MemoryExceeded { bytes: usize },

    /// Complexity increased significantly
    ///
    /// Complexity delta triggers refactor review:
    /// - Extract functions/methods
    /// - Introduce abstractions
    /// - Simplify control flow
    ComplexityIncreased { delta: f64 },
}

impl Trigger {
    /// Check if trigger condition is met
    ///
    /// Evaluates the trigger against the current context to determine
    /// if the condition has been satisfied.
    pub fn is_triggered(&self, ctx: &TriggerContext) -> bool {
        match self {
            Self::FilesChanged(n) => ctx.files_changed >= *n,
            Self::NewModuleCreated => ctx.new_modules > 0,
            Self::TestCountDoubled => {
                ctx.baseline_test_count > 0
                    && ctx.test_count >= ctx.baseline_test_count * 2
            }
            Self::RewardPlateau { attempts } => ctx.plateau_count >= *attempts,
            Self::CoverageDropped { threshold } => ctx.coverage < *threshold,
            Self::MemoryExceeded { bytes } => ctx.memory_bytes > *bytes,
            Self::ComplexityIncreased { delta } => ctx.complexity_delta > *delta,
        }
    }
}

/// Context for evaluating triggers
///
/// Aggregates metrics from verification results and history
/// to provide a complete picture for trigger evaluation.
#[derive(Debug, Clone, Default)]
pub struct TriggerContext {
    /// Number of files changed in this iteration
    pub files_changed: usize,

    /// Number of new modules created
    pub new_modules: usize,

    /// Current test count
    pub test_count: usize,

    /// Baseline test count for comparison
    pub baseline_test_count: usize,

    /// Number of consecutive results with same pass/fail status
    pub plateau_count: u32,

    /// Current code coverage (0.0 to 1.0)
    pub coverage: f64,

    /// Current memory usage in bytes
    pub memory_bytes: usize,

    /// Change in complexity metric
    pub complexity_delta: f64,
}

impl TriggerContext {
    /// Create a new empty context
    pub fn new() -> Self {
        Self::default()
    }

    /// Set files changed count
    pub fn with_files_changed(mut self, count: usize) -> Self {
        self.files_changed = count;
        self
    }

    /// Set new modules count
    pub fn with_new_modules(mut self, count: usize) -> Self {
        self.new_modules = count;
        self
    }

    /// Set test counts
    pub fn with_test_count(mut self, current: usize, baseline: usize) -> Self {
        self.test_count = current;
        self.baseline_test_count = baseline;
        self
    }

    /// Set plateau count
    pub fn with_plateau(mut self, count: u32) -> Self {
        self.plateau_count = count;
        self
    }

    /// Set coverage
    pub fn with_coverage(mut self, coverage: f64) -> Self {
        self.coverage = coverage;
        self
    }

    /// Set memory usage
    pub fn with_memory(mut self, bytes: usize) -> Self {
        self.memory_bytes = bytes;
        self
    }

    /// Set complexity delta
    pub fn with_complexity_delta(mut self, delta: f64) -> Self {
        self.complexity_delta = delta;
        self
    }
}
