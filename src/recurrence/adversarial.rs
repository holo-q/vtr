//! Adversarial input generation
//!
//! "What input would break this?" - The question every developer should ask.
//! This module generates edge case suggestions by thinking adversarially.
//!
//! # The Adversarial Mindset
//!
//! Normal inputs are easy. Edge cases are where bugs hide:
//! - Empty strings, null pointers, zero-length arrays
//! - Boundary values (MAX, MIN, -1, 0)
//! - Concurrent access patterns (race conditions, deadlocks)
//! - Malicious inputs (injection, traversal, overflow)
//!
//! This module systematically generates these cases based on type hints.
//!
//! # Categories
//!
//! - **Empty**: null, "", [], None - the "nothing here" cases
//! - **Boundary**: 0, -1, MAX, MIN - the edges of valid ranges
//! - **Concurrent**: race conditions, deadlocks - parallel execution hazards
//! - **Malicious**: injection, traversal, overflow - attacker inputs
//!
//! Each category reveals different classes of bugs.

/// Generates edge case suggestions based on type information
///
/// Analyzes type hints (String, Vec, i32, etc.) and generates relevant
/// edge cases. Configurable to enable/disable categories.
#[derive(Debug, Clone)]
pub struct AdversarialGenerator {
    /// Include null/empty cases
    ///
    /// Empty strings, None values, zero-length collections.
    /// These often trigger null pointer bugs or unhandled edge cases.
    pub include_empty: bool,

    /// Include boundary cases
    ///
    /// MAX, MIN, 0, -1, overflow values.
    /// These trigger arithmetic bugs, off-by-one errors, integer overflow.
    pub include_boundaries: bool,

    /// Include concurrent cases
    ///
    /// Race conditions, deadlocks, interleaving.
    /// These trigger concurrency bugs that only appear under load.
    pub include_concurrent: bool,

    /// Include malicious input cases
    ///
    /// Injection, traversal, overflow, unicode abuse.
    /// These trigger security vulnerabilities.
    pub include_malicious: bool,
}

impl Default for AdversarialGenerator {
    fn default() -> Self {
        Self {
            include_empty: true,
            include_boundaries: true,
            include_concurrent: true,
            include_malicious: true,
        }
    }
}

impl AdversarialGenerator {
    /// Create a new generator with all categories enabled
    pub fn new() -> Self {
        Self::default()
    }

    /// Enable/disable empty case generation
    pub fn with_empty(mut self, enabled: bool) -> Self {
        self.include_empty = enabled;
        self
    }

    /// Enable/disable boundary case generation
    pub fn with_boundaries(mut self, enabled: bool) -> Self {
        self.include_boundaries = enabled;
        self
    }

    /// Enable/disable concurrent case generation
    pub fn with_concurrent(mut self, enabled: bool) -> Self {
        self.include_concurrent = enabled;
        self
    }

    /// Enable/disable malicious case generation
    pub fn with_malicious(mut self, enabled: bool) -> Self {
        self.include_malicious = enabled;
        self
    }

    /// Generate edge cases based on type hints
    ///
    /// Takes a type hint (e.g., "String", "Vec<i32>", "Option<T>") and
    /// generates relevant edge cases. The type hint is a best-effort string
    /// match - doesn't need to be exact Rust syntax.
    ///
    /// # Example
    ///
    /// ```
    /// use vtr::recurrence::AdversarialGenerator;
    ///
    /// let gen = AdversarialGenerator::new();
    /// let cases = gen.generate("String");
    ///
    /// for case in cases {
    ///     println!("{}: {} - {}", case.kind(), case.name, case.example);
    /// }
    /// ```
    pub fn generate(&self, type_hint: &str) -> Vec<EdgeCase> {
        let mut cases = vec![];

        if self.include_empty {
            cases.extend(self.empty_cases(type_hint));
        }

        if self.include_boundaries {
            cases.extend(self.boundary_cases(type_hint));
        }

        if self.include_concurrent {
            cases.extend(self.concurrent_cases());
        }

        if self.include_malicious {
            cases.extend(self.malicious_cases(type_hint));
        }

        cases
    }

    /// Generate empty/null edge cases
    ///
    /// Context: Empty values often bypass validation or trigger null pointer bugs.
    /// Every input that can be empty should be tested empty.
    fn empty_cases(&self, type_hint: &str) -> Vec<EdgeCase> {
        let mut cases = vec![];

        if type_hint.contains("String") || type_hint.contains("str") || type_hint.contains("&str") {
            cases.push(EdgeCase::empty(
                "Empty string",
                r#""""#,
            ));
            cases.push(EdgeCase::empty(
                "Whitespace only",
                r#""   ""#,
            ));
            cases.push(EdgeCase::empty(
                "Newline only",
                r#""\n""#,
            ));
        }

        if type_hint.contains("Vec") || type_hint.contains("slice") || type_hint.contains("&[") {
            cases.push(EdgeCase::empty(
                "Empty collection",
                "vec![]",
            ));
        }

        if type_hint.contains("Option") {
            cases.push(EdgeCase::empty(
                "None value",
                "None",
            ));
        }

        if type_hint.contains("Result") {
            cases.push(EdgeCase::empty(
                "Err variant",
                "Err(\"error\")",
            ));
        }

        cases
    }

    /// Generate boundary value edge cases
    ///
    /// Context: Off-by-one errors, overflow, underflow - boundaries are where
    /// arithmetic bugs hide. Test the edges of every range.
    fn boundary_cases(&self, type_hint: &str) -> Vec<EdgeCase> {
        let mut cases = vec![];

        // Signed integers
        if type_hint.contains("i32") || type_hint.contains("i64") || type_hint.contains("isize") {
            cases.push(EdgeCase::boundary("Max value", "i64::MAX"));
            cases.push(EdgeCase::boundary("Min value", "i64::MIN"));
            cases.push(EdgeCase::boundary("Zero", "0"));
            cases.push(EdgeCase::boundary("Negative one", "-1"));
            cases.push(EdgeCase::boundary("Just above zero", "1"));
            cases.push(EdgeCase::boundary("Just below zero", "-1"));
        }

        // Unsigned integers
        if type_hint.contains("u32") || type_hint.contains("u64") || type_hint.contains("usize") {
            cases.push(EdgeCase::boundary("Max unsigned", "u64::MAX"));
            cases.push(EdgeCase::boundary("Zero", "0"));
            cases.push(EdgeCase::boundary("One", "1"));
            cases.push(EdgeCase::boundary("Overflow (MAX + 1)", "u64::MAX.wrapping_add(1)"));
        }

        // Floats
        if type_hint.contains("f32") || type_hint.contains("f64") {
            cases.push(EdgeCase::boundary("Infinity", "f64::INFINITY"));
            cases.push(EdgeCase::boundary("Negative infinity", "f64::NEG_INFINITY"));
            cases.push(EdgeCase::boundary("NaN", "f64::NAN"));
            cases.push(EdgeCase::boundary("Zero", "0.0"));
            cases.push(EdgeCase::boundary("Negative zero", "-0.0"));
            cases.push(EdgeCase::boundary("Smallest positive", "f64::MIN_POSITIVE"));
        }

        // Collections (length boundaries)
        if type_hint.contains("Vec") || type_hint.contains("slice") {
            cases.push(EdgeCase::boundary("Single element", "vec![x]"));
            cases.push(EdgeCase::boundary("Two elements (pair)", "vec![x, y]"));
            cases.push(EdgeCase::boundary("Very large collection", "vec![x; 1_000_000]"));
        }

        // Strings (length and character boundaries)
        if type_hint.contains("String") || type_hint.contains("str") {
            cases.push(EdgeCase::boundary("Single character", r#""a""#));
            cases.push(EdgeCase::boundary("Max length string", "[10MB string]"));
        }

        cases
    }

    /// Generate concurrent access edge cases
    ///
    /// Context: Concurrency bugs only appear under specific interleavings.
    /// These cases prompt thinking about parallel access patterns.
    fn concurrent_cases(&self) -> Vec<EdgeCase> {
        vec![
            EdgeCase::concurrent(
                "Simultaneous read/write",
                "Thread A reads while Thread B writes - does data race?",
            ),
            EdgeCase::concurrent(
                "Double-checked locking",
                "Two threads check condition, both see false, both enter critical section",
            ),
            EdgeCase::concurrent(
                "ABA problem",
                "Value changes A→B→A while thread is suspended - CAS succeeds incorrectly",
            ),
            EdgeCase::concurrent(
                "Deadlock pattern",
                "Thread A locks X then Y, Thread B locks Y then X - deadlock",
            ),
            EdgeCase::concurrent(
                "Lost update",
                "Read-modify-write without atomicity - one update lost",
            ),
            EdgeCase::concurrent(
                "Starvation",
                "High-priority threads monopolize resource, low-priority never runs",
            ),
            EdgeCase::concurrent(
                "Thundering herd",
                "Many threads wake simultaneously, all try to acquire same lock",
            ),
        ]
    }

    /// Generate malicious input edge cases
    ///
    /// Context: Attackers don't send normal inputs. Security bugs come from
    /// unexpected, malformed, or deliberately malicious data.
    fn malicious_cases(&self, type_hint: &str) -> Vec<EdgeCase> {
        let mut cases = vec![];

        if type_hint.contains("String") || type_hint.contains("str") {
            // Injection attacks
            cases.push(EdgeCase::malicious(
                "SQL injection",
                r#"'; DROP TABLE users; --"#,
            ));
            cases.push(EdgeCase::malicious(
                "Command injection",
                r#"; rm -rf / #"#,
            ));
            cases.push(EdgeCase::malicious(
                "XSS injection",
                r#"<script>alert('xss')</script>"#,
            ));

            // Path traversal
            cases.push(EdgeCase::malicious(
                "Path traversal (unix)",
                "../../../etc/passwd",
            ));
            cases.push(EdgeCase::malicious(
                "Path traversal (windows)",
                r"..\..\..\..\windows\system32\config\sam",
            ));
            cases.push(EdgeCase::malicious(
                "Absolute path",
                "/etc/passwd",
            ));

            // Unicode abuse
            cases.push(EdgeCase::malicious(
                "Null byte injection",
                "filename\\x00.txt",
            ));
            cases.push(EdgeCase::malicious(
                "Zero-width characters",
                "hello\\u200B\\u200C\\u200Dworld",
            ));
            cases.push(EdgeCase::malicious(
                "Right-to-left override",
                "\\u202Emalicious.txt",
            ));
            cases.push(EdgeCase::malicious(
                "Homoglyph attack",
                "gооgle.com (using Cyrillic о)",
            ));

            // Buffer overflow
            cases.push(EdgeCase::malicious(
                "Very long string",
                "[10MB of 'A']",
            ));
            cases.push(EdgeCase::malicious(
                "Repeated pattern",
                "AAAA".repeat(1_000_000).as_str(),
            ));

            // Format string
            cases.push(EdgeCase::malicious(
                "Format string attack",
                "%s%s%s%s%s%s",
            ));

            // Newline injection
            cases.push(EdgeCase::malicious(
                "CRLF injection",
                "header\\r\\nInjected: value",
            ));
        }

        // Integer overflow/underflow
        if type_hint.contains("i32") || type_hint.contains("i64") || type_hint.contains("u32") || type_hint.contains("u64") {
            cases.push(EdgeCase::malicious(
                "Integer overflow",
                "MAX + 1 (wrapping or panic?)",
            ));
            cases.push(EdgeCase::malicious(
                "Integer underflow",
                "0 - 1 (for unsigned)",
            ));
            cases.push(EdgeCase::malicious(
                "Arithmetic overflow",
                "Large number * large number",
            ));
        }

        // Collection exhaustion
        if type_hint.contains("Vec") || type_hint.contains("HashMap") {
            cases.push(EdgeCase::malicious(
                "Memory exhaustion",
                "Allocate until OOM",
            ));
            cases.push(EdgeCase::malicious(
                "Hash collision",
                "Many keys with same hash (DoS HashMap)",
            ));
        }

        cases
    }
}

/// An edge case suggestion with context
///
/// Represents a specific adversarial input to test, categorized by kind
/// (empty, boundary, concurrent, malicious).
#[derive(Debug, Clone)]
pub struct EdgeCase {
    /// The kind of edge case
    pub kind: EdgeCaseKind,

    /// Human-readable name
    pub name: String,

    /// Example value or scenario description
    ///
    /// For simple cases: the literal value to test
    /// For complex cases: a description of the scenario
    pub example: String,
}

impl EdgeCase {
    /// Create an empty/null edge case
    pub fn empty(name: &str, example: &str) -> Self {
        Self {
            kind: EdgeCaseKind::Empty,
            name: name.into(),
            example: example.into(),
        }
    }

    /// Create a boundary value edge case
    pub fn boundary(name: &str, example: &str) -> Self {
        Self {
            kind: EdgeCaseKind::Boundary,
            name: name.into(),
            example: example.into(),
        }
    }

    /// Create a concurrent access edge case
    pub fn concurrent(name: &str, example: &str) -> Self {
        Self {
            kind: EdgeCaseKind::Concurrent,
            name: name.into(),
            example: example.into(),
        }
    }

    /// Create a malicious input edge case
    pub fn malicious(name: &str, example: &str) -> Self {
        Self {
            kind: EdgeCaseKind::Malicious,
            name: name.into(),
            example: example.into(),
        }
    }

    /// Get the kind as a string
    pub fn kind(&self) -> &str {
        self.kind.as_str()
    }
}

/// Kind of edge case
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EdgeCaseKind {
    /// Empty/null value
    ///
    /// Triggers: null pointer bugs, empty collection edge cases,
    /// unhandled None/Err variants
    Empty,

    /// Boundary value (0, MAX, MIN, -1)
    ///
    /// Triggers: off-by-one errors, integer overflow/underflow,
    /// floating point special values (NaN, Inf)
    Boundary,

    /// Concurrent access pattern
    ///
    /// Triggers: race conditions, deadlocks, ABA problems,
    /// lost updates, starvation
    Concurrent,

    /// Malicious input
    ///
    /// Triggers: injection attacks, path traversal, buffer overflow,
    /// unicode abuse, DoS via resource exhaustion
    Malicious,
}

impl EdgeCaseKind {
    /// Get the kind as a string
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Empty => "Empty",
            Self::Boundary => "Boundary",
            Self::Concurrent => "Concurrent",
            Self::Malicious => "Malicious",
        }
    }

    /// Get priority (0 = highest)
    ///
    /// Malicious and concurrent cases are highest priority because they
    /// represent security and correctness bugs that only appear in production.
    pub fn priority(&self) -> u8 {
        match self {
            Self::Malicious => 0,   // Security bugs
            Self::Concurrent => 1,  // Correctness bugs under load
            Self::Boundary => 2,    // Arithmetic bugs
            Self::Empty => 3,       // Common but usually caught early
        }
    }
}

impl std::fmt::Display for EdgeCaseKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.as_str())
    }
}
