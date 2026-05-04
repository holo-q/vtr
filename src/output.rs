//! VTR-style terminal output
//!
//! Produces clear, colorful output for test results. Inspired by
//! Rust's test harness but optimized for AI signal transmission.
//!
//! # Output Format
//!
//! ```text
//! ═══ TEST STATUS ═══
//!
//! ALL TESTS PASSED?  YES
//!
//! ═══ Checks ═══
//! ✓ Process Running    howm-desktop alive
//! ✓ Desktop Windows    1 window(s) created
//! ✗ Focus Test         expected win1, got win2
//!
//! Passed: 2/3
//! Time: 1.234s
//! ```
//!
//! # Design Philosophy
//!
//! - **Signal density**: Every line carries information
//! - **Instant clarity**: Pass/fail visible at a glance
//! - **Color semantics**: Green = good, Red = bad, Yellow = warning
//! - **Scannable**: Aligned columns, consistent spacing
//! - **No clutter**: No framework noise, just the facts

use crate::collector::TestResult;
use crate::signals::RewardSignal;
use std::fmt;
use std::time::Duration;

/// ANSI color codes
///
/// We use raw ANSI escapes instead of a crate dependency.
/// Terminal color support is universal in 2025.
mod colors {
    pub const RESET: &str = "\x1b[0m";
    pub const BOLD: &str = "\x1b[1m";
    pub const GREEN: &str = "\x1b[32m";
    pub const RED: &str = "\x1b[31m";
    pub const YELLOW: &str = "\x1b[33m";
    pub const CYAN: &str = "\x1b[36m";
    pub const DIM: &str = "\x1b[2m";
}

/// Print VTR-formatted results
///
/// Main entry point for test result output. Prints:
/// - Overall pass/fail status (large, bold)
/// - Individual test results with aligned columns
/// - Summary statistics (passed/total, elapsed time)
pub fn print_results(title: &str, results: &[TestResult], elapsed: Duration) {
    let passed = results.iter().filter(|r| r.passed).count();
    let total = results.len();
    let all_pass = passed == total;

    println!();
    println!("{}═══ {} ═══{}", colors::BOLD, title, colors::RESET);
    println!();

    let status = if all_pass {
        format!("{}YES{}", colors::GREEN, colors::RESET)
    } else {
        format!("{}NO{}", colors::RED, colors::RESET)
    };
    println!(
        "{}ALL TESTS PASSED?{}  {}",
        colors::BOLD,
        colors::RESET,
        status
    );
    println!();

    println!("{}═══ Checks ═══{}", colors::BOLD, colors::RESET);
    for result in results {
        println!("{}", format_result(result));
    }

    println!();
    println!("Passed: {}/{}", passed, total);
    println!(
        "{}Time: {:.3}s{}",
        colors::DIM,
        elapsed.as_secs_f64(),
        colors::RESET
    );
    println!();
}

/// Format a single result line
///
/// Produces a line like:
/// ```text
/// ✓ Process Running    howm-desktop alive
/// ```
///
/// - Status icon (✓/✗) is colored
/// - Name is padded to 18 chars for alignment
/// - Detail follows on the same line
pub fn format_result(result: &TestResult) -> String {
    let status = if result.passed {
        format!("{}✓{}", colors::GREEN, colors::RESET)
    } else {
        format!("{}✗{}", colors::RED, colors::RESET)
    };

    // 18 char width for name column provides good alignment
    // without wasting horizontal space
    format!("{} {:18} {}", status, result.name, result.detail)
}

/// Print a scalar signal
///
/// Displays scalar value with normalization and color:
/// ```text
///   ✓ latency: 45.20ms (normalized: 1.00)
/// ```
pub fn print_scalar(signal: &impl RewardSignal) {
    let color = if signal.target_met() {
        colors::GREEN
    } else {
        colors::YELLOW
    };

    println!(
        "  {} {}: {:.2} (normalized: {:.2}){}",
        color,
        signal.name(),
        signal.value(),
        signal.normalized(),
        colors::RESET
    );
}

/// Print reward summary
///
/// Shows all signals with weighted aggregate:
/// ```text
/// ═══ Rewards ═══
///   ✓ latency = 45.20 (norm: 1.00, weight: 1.0)
///   ○ coverage = 75.00 (norm: 0.94, weight: 2.0)
///
///   Aggregate: 96.0%
/// ```
///
/// This is the "score" view for AI training - aggregate reward
/// combines all signals into a single gradient.
pub fn print_reward_summary(signals: &[Box<dyn RewardSignal>]) {
    println!();
    println!("{}═══ Rewards ═══{}", colors::BOLD, colors::RESET);

    let total_weight: f64 = signals.iter().map(|s| s.weight()).sum();
    let weighted_sum: f64 = signals.iter().map(|s| s.normalized() * s.weight()).sum();
    let aggregate = if total_weight > 0.0 {
        weighted_sum / total_weight
    } else {
        0.0
    };

    for signal in signals {
        let met = if signal.target_met() { "✓" } else { "○" };
        let color = if signal.target_met() {
            colors::GREEN
        } else {
            colors::YELLOW
        };
        println!(
            "  {}{}{} {} = {:.2} (norm: {:.2}, weight: {:.1})",
            color,
            met,
            colors::RESET,
            signal.name(),
            signal.value(),
            signal.normalized(),
            signal.weight()
        );
    }

    println!();
    let agg_color = if aggregate >= 0.8 {
        colors::GREEN
    } else if aggregate >= 0.5 {
        colors::YELLOW
    } else {
        colors::RED
    };
    println!(
        "  {}Aggregate: {:.1}%{}",
        agg_color,
        aggregate * 100.0,
        colors::RESET
    );
    println!();
}

/// Implement Display for TestResult
///
/// Allows using TestResult in format! and println! directly:
/// ```rust,ignore
/// use vtr::TestResult;
/// let result = TestResult::pass("test", "ok");
/// println!("{}", result);  // Uses format_result
/// ```
impl fmt::Display for TestResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", format_result(self))
    }
}
