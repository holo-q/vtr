//! VTR test report generation
//!
//! Produces rich output from test results:
//! - Per-test results with signals
//! - Aggregate score with progress bars
//! - Trace excerpts on failure
//! - NeverDone action suggestions

use super::types::VtrTestResult;
use crate::recurrence::{Action, ActionKind, NeverDone};
use crate::signals::RewardSignal;
use crate::Direction;
use nu_ansi_term::{Color, Style};
use std::io::{self, Write};

/// Aggregated VTR test report
pub struct VtrReport {
    /// All test results (name, result)
    pub results: Vec<(String, VtrTestResult)>,
    /// Total duration
    pub duration: std::time::Duration,
}

impl VtrReport {
    /// Create a new empty report
    pub fn new() -> Self {
        Self {
            results: Vec::new(),
            duration: std::time::Duration::ZERO,
        }
    }

    /// Add a test result
    pub fn add_result(&mut self, name: String, result: VtrTestResult) {
        self.results.push((name, result));
    }

    /// Set total duration
    pub fn with_duration(mut self, duration: std::time::Duration) -> Self {
        self.duration = duration;
        self
    }

    /// Get aggregate score (0.0 to 1.0)
    ///
    /// Aggregates all signals across all tests. If no signals exist,
    /// falls back to simple pass/fail ratio.
    pub fn aggregate_score(&self) -> f64 {
        let all_signals: Vec<_> = self
            .results
            .iter()
            .flat_map(|(_, r)| r.signals.iter())
            .collect();

        if all_signals.is_empty() {
            // No signals - use pass/fail ratio
            let passed = self.results.iter().filter(|(_, r)| r.passed).count();
            if self.results.is_empty() {
                1.0
            } else {
                passed as f64 / self.results.len() as f64
            }
        } else {
            // Average normalized signal values
            all_signals.iter().map(|s| s.normalized()).sum::<f64>() / all_signals.len() as f64
        }
    }

    /// Print the full report to stdout
    pub fn print(&self) {
        let mut stdout = io::stdout();
        self.write_to(&mut stdout).unwrap();
    }

    /// Write report to any writer
    ///
    /// This enables testing the report output and redirecting to files/buffers.
    /// Automatically detects TTY for color output.
    pub fn write_to<W: Write>(&self, w: &mut W) -> io::Result<()> {
        let use_color = atty::is(atty::Stream::Stdout);

        // Header
        writeln!(w)?;
        if use_color {
            writeln!(
                w,
                "{}",
                Style::new().bold().paint("═══ VTR Test Report ═══")
            )?;
        } else {
            writeln!(w, "=== VTR Test Report ===")?;
        }
        writeln!(w)?;

        // Summary
        let passed = self.results.iter().filter(|(_, r)| r.passed).count();
        let failed = self.results.len() - passed;

        write!(w, "Tests: ")?;
        if use_color {
            write!(w, "{} passed", Color::Green.paint(passed.to_string()))?;
            write!(
                w,
                ", {} failed",
                if failed > 0 {
                    Color::Red.paint(failed.to_string()).to_string()
                } else {
                    "0".to_string()
                }
            )?;
        } else {
            write!(w, "{} passed, {} failed", passed, failed)?;
        }
        writeln!(w, ", {} total", self.results.len())?;
        writeln!(w, "Time: {:.3}s", self.duration.as_secs_f64())?;
        writeln!(w)?;

        // Results table
        self.write_results_table(w, use_color)?;

        // Signals summary
        self.write_signals_summary(w, use_color)?;

        // Traces (only for failed tests)
        self.write_traces(w, use_color)?;

        // Actions
        self.write_actions(w, use_color)?;

        // Final status
        writeln!(w)?;
        let status = if failed == 0 {
            if use_color {
                Color::Green.bold().paint("Status: PASS").to_string()
            } else {
                "Status: PASS".to_string()
            }
        } else {
            if use_color {
                Color::Red
                    .bold()
                    .paint(format!("Status: FAILED ({} test failed)", failed))
                    .to_string()
            } else {
                format!("Status: FAILED ({} test failed)", failed)
            }
        };
        writeln!(w, "{}", status)?;

        Ok(())
    }

    fn write_results_table<W: Write>(&self, w: &mut W, use_color: bool) -> io::Result<()> {
        writeln!(
            w,
            "┌─────────────────────────────────────────────────────────────────────┐"
        )?;
        writeln!(
            w,
            "│ Results                                                             │"
        )?;
        writeln!(
            w,
            "├─────────────────────────────────────────────────────────────────────┤"
        )?;

        for (name, result) in &self.results {
            let status = if result.passed {
                if use_color {
                    Color::Green.paint("✓").to_string()
                } else {
                    "✓".to_string()
                }
            } else {
                if use_color {
                    Color::Red.paint("✗").to_string()
                } else {
                    "✗".to_string()
                }
            };

            let timing = format!("{}ms", result.duration.as_millis());

            // Format signals inline
            let signals_str: String = result
                .signals
                .iter()
                .map(|s| {
                    let met = if s.target_met() { "✓" } else { "⚠" };
                    format!("{}={:.0}{}", s.name(), s.value(), met)
                })
                .collect::<Vec<_>>()
                .join(" ");

            let error_str = if let Some(ref err) = result.error {
                format!(" error: \"{}\"", truncate(err, 30))
            } else {
                String::new()
            };

            writeln!(
                w,
                "│ {} {:<25} {:>6}   {:<20}{}│",
                status,
                truncate(name, 25),
                timing,
                truncate(&signals_str, 20),
                error_str
            )?;
        }

        writeln!(
            w,
            "└─────────────────────────────────────────────────────────────────────┘"
        )?;
        writeln!(w)?;

        Ok(())
    }

    fn write_signals_summary<W: Write>(&self, w: &mut W, use_color: bool) -> io::Result<()> {
        let all_signals: Vec<_> = self
            .results
            .iter()
            .flat_map(|(_, r)| r.signals.iter())
            .collect();

        if all_signals.is_empty() {
            return Ok(());
        }

        writeln!(
            w,
            "┌─────────────────────────────────────────────────────────────────────┐"
        )?;
        writeln!(
            w,
            "│ Signals                                                             │"
        )?;
        writeln!(
            w,
            "├─────────────────────────────────────────────────────────────────────┤"
        )?;

        for signal in &all_signals {
            let bar = progress_bar(signal.normalized(), 10);
            let direction = match signal.direction() {
                Direction::Minimize => "↓ minimize",
                Direction::Maximize => "↑ maximize",
                Direction::Target(_) => "= target",
            };

            let met = if signal.target_met() {
                if use_color {
                    Color::Green.paint("✓").to_string()
                } else {
                    "✓".to_string()
                }
            } else {
                if use_color {
                    Color::Yellow.paint("⚠").to_string()
                } else {
                    "⚠".to_string()
                }
            };

            writeln!(
                w,
                "│ {:<14} {:>6.0}  [{}] target={:<6.0} {:>10}  {} │",
                signal.name(),
                signal.value(),
                bar,
                match signal.direction() {
                    Direction::Target(t) => t,
                    _ => signal.value(), // Use value as reference for min/max display
                },
                direction,
                met
            )?;
        }

        writeln!(
            w,
            "├─────────────────────────────────────────────────────────────────────┤"
        )?;
        writeln!(
            w,
            "│ Aggregate Score: {:.2}                                               │",
            self.aggregate_score()
        )?;
        writeln!(
            w,
            "└─────────────────────────────────────────────────────────────────────┘"
        )?;
        writeln!(w)?;

        Ok(())
    }

    fn write_traces<W: Write>(&self, w: &mut W, use_color: bool) -> io::Result<()> {
        let failed_with_traces: Vec<_> = self
            .results
            .iter()
            .filter(|(_, r)| !r.passed && !r.traces.is_empty())
            .collect();

        if failed_with_traces.is_empty() {
            return Ok(());
        }

        writeln!(
            w,
            "┌─────────────────────────────────────────────────────────────────────┐"
        )?;
        writeln!(
            w,
            "│ Trace (failed tests)                                                │"
        )?;
        writeln!(
            w,
            "├─────────────────────────────────────────────────────────────────────┤"
        )?;

        for (name, result) in failed_with_traces {
            writeln!(
                w,
                "│ {}:                                                               │",
                name
            )?;
            for trace in result.traces.iter().take(10) {
                writeln!(w, "│   {}│", truncate(&trace.format_line(use_color), 60))?;
            }
        }

        writeln!(
            w,
            "└─────────────────────────────────────────────────────────────────────┘"
        )?;
        writeln!(w)?;

        Ok(())
    }

    fn write_actions<W: Write>(&self, w: &mut W, _use_color: bool) -> io::Result<()> {
        // Generate actions using NeverDone
        let _never_done = NeverDone::new();

        // Collect all signals
        let all_signals: Vec<_> = self
            .results
            .iter()
            .flat_map(|(_, r)| r.signals.clone())
            .collect();

        // Generate actions based on results
        let mut actions: Vec<Action> = Vec::new();

        // Add fix actions for failed tests
        for (name, result) in &self.results {
            if !result.passed {
                actions.push(Action {
                    kind: ActionKind::Task,
                    message: format!(
                        "Fix {}: {}",
                        name,
                        result.error.as_deref().unwrap_or("test failed")
                    ),
                    priority: 1,
                });
            }
        }

        // Add suggestions for signals not meeting targets
        for signal in &all_signals {
            if !signal.target_met() {
                let suggestion = match signal.direction() {
                    Direction::Minimize => format!(
                        "Optimize {}: {:.0} → {:.0}",
                        signal.name(),
                        signal.value(),
                        0.0
                    ),
                    Direction::Maximize => {
                        format!("Improve {}: {:.0} → higher", signal.name(), signal.value())
                    }
                    Direction::Target(t) => {
                        format!("Adjust {}: {:.0} → {:.0}", signal.name(), signal.value(), t)
                    }
                };
                actions.push(Action {
                    kind: ActionKind::Prompt,
                    message: suggestion,
                    priority: 2,
                });
            }
        }

        // Add coverage suggestion if no signals
        if all_signals.is_empty() && self.results.iter().all(|(_, r)| r.passed) {
            actions.push(Action {
                kind: ActionKind::Prompt,
                message: "Consider adding vtr::signal!() calls to track metrics".to_string(),
                priority: 3,
            });
        }

        if actions.is_empty() {
            return Ok(());
        }

        writeln!(
            w,
            "┌─────────────────────────────────────────────────────────────────────┐"
        )?;
        writeln!(
            w,
            "│ Actions                                                             │"
        )?;
        writeln!(
            w,
            "├─────────────────────────────────────────────────────────────────────┤"
        )?;

        for action in actions.iter().take(5) {
            let icon = match action.kind {
                ActionKind::Task => "📋",
                ActionKind::Prompt => "💭",
                ActionKind::MetaReview => "🔍",
                ActionKind::Commit => "✅",
            };
            writeln!(w, "│ {} {:<60}│", icon, truncate(&action.message, 60))?;
        }

        writeln!(
            w,
            "└─────────────────────────────────────────────────────────────────────┘"
        )?;

        Ok(())
    }
}

impl Default for VtrReport {
    fn default() -> Self {
        Self::new()
    }
}

/// Generate a progress bar string
///
/// Creates a visual progress bar from normalized value (0.0 to 1.0).
/// Uses Unicode block characters for a smooth appearance.
fn progress_bar(normalized: f64, width: usize) -> String {
    let filled = (normalized * width as f64).round() as usize;
    let empty = width.saturating_sub(filled);
    format!("{}{}", "█".repeat(filled), "░".repeat(empty))
}

/// Truncate a string with ellipsis
///
/// Ensures strings fit within table columns without breaking alignment.
/// Adds ellipsis (…) when truncation occurs.
fn truncate(s: &str, max_len: usize) -> String {
    if s.len() <= max_len {
        s.to_string()
    } else {
        format!("{}…", &s[..max_len - 1])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::signals::ScalarSignal;
    use std::time::Duration;

    #[test]
    fn progress_bar_rendering() {
        assert_eq!(progress_bar(0.0, 10), "░░░░░░░░░░");
        assert_eq!(progress_bar(0.5, 10), "█████░░░░░");
        assert_eq!(progress_bar(1.0, 10), "██████████");
    }

    #[test]
    fn truncate_preserves_short_strings() {
        assert_eq!(truncate("short", 10), "short");
    }

    #[test]
    fn truncate_adds_ellipsis() {
        assert_eq!(truncate("very long string", 8), "very lo…");
    }

    #[test]
    fn report_aggregate_with_no_tests() {
        let report = VtrReport::new();
        assert_eq!(report.aggregate_score(), 1.0);
    }

    #[test]
    fn report_aggregate_with_pass_fail() {
        let mut report = VtrReport::new();
        report.add_result(
            "test1".to_string(),
            VtrTestResult {
                passed: true,
                duration: Duration::from_millis(10),
                error: None,
                signals: vec![],
                traces: vec![],
            },
        );
        report.add_result(
            "test2".to_string(),
            VtrTestResult {
                passed: false,
                duration: Duration::from_millis(10),
                error: Some("failed".to_string()),
                signals: vec![],
                traces: vec![],
            },
        );

        assert_eq!(report.aggregate_score(), 0.5);
    }

    #[test]
    fn report_aggregate_with_signals() {
        let mut report = VtrReport::new();

        let signal1 = ScalarSignal::maximize("coverage", 0.8, 0.9);
        let signal2 = ScalarSignal::minimize("latency", 100.0, 50.0);

        report.add_result(
            "test1".to_string(),
            VtrTestResult {
                passed: true,
                duration: Duration::from_millis(10),
                error: None,
                signals: vec![signal1],
                traces: vec![],
            },
        );

        report.add_result(
            "test2".to_string(),
            VtrTestResult {
                passed: true,
                duration: Duration::from_millis(10),
                error: None,
                signals: vec![signal2],
                traces: vec![],
            },
        );

        // Average of normalized signals
        let score = report.aggregate_score();
        assert!(score > 0.0 && score <= 1.0);
    }
}
