//! State comparison engine
//!
//! Compares two WmStateSnapshots with configurable tolerances.
//! Produces detailed deviation reports suitable for VTR rewards.
//!
//! # Example
//!
//! ```text
//! use vtr::x11::{WmStateSnapshot, ComparisonResult, Tolerance};
//!
//! let expected = xfwm4_session.capture_state()?;
//! let actual = howm_session.capture_state()?;
//!
//! let tolerance = Tolerance::default().position(5);  // 5px tolerance
//! let result = ComparisonResult::compare(&expected, &actual, &tolerance);
//!
//! if result.equivalent {
//!     println!("States match!");
//! } else {
//!     println!("Deviations:\n{}", result.report());
//! }
//! ```

use super::state::{WindowState, WmStateSnapshot};
use super::Window;
use crate::signals::BinarySignal;

/// Tolerance configuration for state comparison
///
/// Controls how strictly states are compared. Useful for allowing
/// minor implementation differences that don't affect behavior.
#[derive(Debug, Clone)]
pub struct Tolerance {
    /// Maximum position difference in pixels (default: 0)
    pub position: i16,

    /// Maximum size difference in pixels (default: 0)
    pub size: u16,

    /// Ignore differences in frame extents (default: false)
    pub ignore_frame_diff: bool,

    /// Ignore stacking order differences (default: false)
    pub ignore_stacking: bool,

    /// Ignore desktop assignment differences (default: false)
    pub ignore_desktop: bool,

    /// Ignore global state differences (num_desktops, workarea, etc.)
    pub ignore_global: bool,

    /// States to ignore when comparing (e.g., WM-specific states)
    pub ignore_states: Vec<String>,
}

impl Default for Tolerance {
    fn default() -> Self {
        Self {
            position: 0,
            size: 0,
            ignore_frame_diff: false,
            ignore_stacking: false,
            ignore_desktop: false,
            ignore_global: false,
            ignore_states: vec![],
        }
    }
}

impl Tolerance {
    /// Set position tolerance in pixels
    pub fn position(mut self, pixels: i16) -> Self {
        self.position = pixels;
        self
    }

    /// Set size tolerance in pixels
    pub fn size(mut self, pixels: u16) -> Self {
        self.size = pixels;
        self
    }

    /// Ignore frame extent differences
    pub fn ignore_frames(mut self) -> Self {
        self.ignore_frame_diff = true;
        self
    }

    /// Ignore stacking order
    pub fn ignore_stacking(mut self) -> Self {
        self.ignore_stacking = true;
        self
    }

    /// Ignore desktop assignments
    pub fn ignore_desktop(mut self) -> Self {
        self.ignore_desktop = true;
        self
    }

    /// Ignore global state (num_desktops, workarea, etc.)
    pub fn ignore_global(mut self) -> Self {
        self.ignore_global = true;
        self
    }

    /// Add state to ignore
    pub fn ignore_state(mut self, state: impl Into<String>) -> Self {
        self.ignore_states.push(state.into());
        self
    }

    /// Common preset: require exact match
    pub fn strict() -> Self {
        Self::default()
    }

    /// Common preset: allow 5px position/size variance
    pub fn relaxed() -> Self {
        Self::default().position(5).size(5)
    }

    /// Common preset: only compare major state, not exact positions
    ///
    /// Ignores global state (num_desktops, workarea) and frame differences.
    /// Good for checking that windows are generally in expected state
    /// without requiring exact position/configuration match.
    pub fn behavioral() -> Self {
        Self::default()
            .position(50)
            .size(50)
            .ignore_frames()
            .ignore_global()
    }
}

/// A single deviation between expected and actual state
#[derive(Debug, Clone)]
pub struct Deviation {
    /// Window this deviation applies to (0 for global deviations)
    pub window: Window,

    /// Kind of deviation
    pub kind: DeviationKind,

    /// Human-readable description of expected value
    pub expected: String,

    /// Human-readable description of actual value
    pub actual: String,
}

/// Types of deviations that can occur
#[derive(Debug, Clone)]
pub enum DeviationKind {
    /// Window position differs
    Position { dx: i16, dy: i16 },

    /// Window size differs
    Size { dw: i16, dh: i16 },

    /// Window states differ
    State {
        missing: Vec<String>,
        extra: Vec<String>,
    },

    /// Stacking position differs
    Stacking {
        expected_pos: usize,
        actual_pos: usize,
    },

    /// Desktop assignment differs
    Desktop { expected: u32, actual: u32 },

    /// Window exists in expected but not in actual
    MissingWindow,

    /// Window exists in actual but not in expected
    ExtraWindow,

    /// Active window differs
    ActiveWindow,

    /// Current desktop differs
    CurrentDesktop,

    /// Number of desktops differs
    NumDesktops,

    /// Workarea differs
    Workarea,
}

impl std::fmt::Display for DeviationKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DeviationKind::Position { dx, dy } => write!(f, "position Δ({}, {})", dx, dy),
            DeviationKind::Size { dw, dh } => write!(f, "size Δ({}, {})", dw, dh),
            DeviationKind::State { missing, extra } => {
                write!(f, "states (missing: {:?}, extra: {:?})", missing, extra)
            }
            DeviationKind::Stacking {
                expected_pos,
                actual_pos,
            } => {
                write!(f, "stacking ({} → {})", expected_pos, actual_pos)
            }
            DeviationKind::Desktop { expected, actual } => {
                write!(f, "desktop ({} → {})", expected, actual)
            }
            DeviationKind::MissingWindow => write!(f, "window missing"),
            DeviationKind::ExtraWindow => write!(f, "extra window"),
            DeviationKind::ActiveWindow => write!(f, "active window differs"),
            DeviationKind::CurrentDesktop => write!(f, "current desktop differs"),
            DeviationKind::NumDesktops => write!(f, "number of desktops differs"),
            DeviationKind::Workarea => write!(f, "workarea differs"),
        }
    }
}

/// Result of comparing two WM state snapshots
#[derive(Debug)]
pub struct ComparisonResult {
    /// Whether states are equivalent (within tolerances)
    pub equivalent: bool,

    /// All detected deviations
    pub deviations: Vec<Deviation>,

    /// Number of windows compared
    pub windows_compared: usize,

    /// Number of windows that matched
    pub windows_matched: usize,
}

impl ComparisonResult {
    /// Compare two state snapshots
    pub fn compare(
        expected: &WmStateSnapshot,
        actual: &WmStateSnapshot,
        tolerance: &Tolerance,
    ) -> Self {
        let mut deviations = Vec::new();
        let mut windows_matched = 0;

        // Compare global state (skip if ignore_global is set)
        if !tolerance.ignore_global {
            if expected.active_window != actual.active_window {
                deviations.push(Deviation {
                    window: 0,
                    kind: DeviationKind::ActiveWindow,
                    expected: format!("{:?}", expected.active_window),
                    actual: format!("{:?}", actual.active_window),
                });
            }

            if expected.current_desktop != actual.current_desktop && !tolerance.ignore_desktop {
                deviations.push(Deviation {
                    window: 0,
                    kind: DeviationKind::CurrentDesktop,
                    expected: expected.current_desktop.to_string(),
                    actual: actual.current_desktop.to_string(),
                });
            }

            if expected.num_desktops != actual.num_desktops {
                deviations.push(Deviation {
                    window: 0,
                    kind: DeviationKind::NumDesktops,
                    expected: expected.num_desktops.to_string(),
                    actual: actual.num_desktops.to_string(),
                });
            }

            if expected.workarea != actual.workarea {
                deviations.push(Deviation {
                    window: 0,
                    kind: DeviationKind::Workarea,
                    expected: format!("{:?}", expected.workarea),
                    actual: format!("{:?}", actual.workarea),
                });
            }
        }

        // Compare stacking order
        if !tolerance.ignore_stacking && expected.stacking_order != actual.stacking_order {
            // Find specific stacking differences
            for (i, &window) in expected.stacking_order.iter().enumerate() {
                if let Some(actual_pos) = actual.stacking_order.iter().position(|&w| w == window) {
                    if i != actual_pos {
                        deviations.push(Deviation {
                            window,
                            kind: DeviationKind::Stacking {
                                expected_pos: i,
                                actual_pos,
                            },
                            expected: format!("position {}", i),
                            actual: format!("position {}", actual_pos),
                        });
                    }
                }
            }
        }

        // Compare individual windows
        // Match windows by name/class since IDs differ across X sessions
        let windows_compared = expected.windows.len();
        let mut matched_actual_indices: Vec<bool> = vec![false; actual.windows.len()];

        for expected_win in &expected.windows {
            if let Some((idx, actual_win)) = find_matching_window(expected_win, &actual.windows) {
                matched_actual_indices[idx] = true;
                let win_devs = compare_windows(expected_win, actual_win, tolerance);
                if win_devs.is_empty() {
                    windows_matched += 1;
                } else {
                    deviations.extend(win_devs);
                }
            } else {
                deviations.push(Deviation {
                    window: expected_win.id,
                    kind: DeviationKind::MissingWindow,
                    expected: format!(
                        "window {:x} ({})",
                        expected_win.id,
                        expected_win.name.as_deref().unwrap_or("unnamed")
                    ),
                    actual: "not found".to_string(),
                });
            }
        }

        // Check for extra windows in actual that weren't matched
        for (i, actual_win) in actual.windows.iter().enumerate() {
            if !matched_actual_indices[i] {
                deviations.push(Deviation {
                    window: actual_win.id,
                    kind: DeviationKind::ExtraWindow,
                    expected: "not expected".to_string(),
                    actual: format!(
                        "window {:x} ({})",
                        actual_win.id,
                        actual_win.name.as_deref().unwrap_or("unnamed")
                    ),
                });
            }
        }

        ComparisonResult {
            equivalent: deviations.is_empty(),
            deviations,
            windows_compared,
            windows_matched,
        }
    }

    /// Generate VTR binary signal from comparison
    pub fn to_signal(&self) -> BinarySignal {
        if self.equivalent {
            BinarySignal::pass(
                "state_comparison",
                format!(
                    "{}/{} windows matched",
                    self.windows_matched, self.windows_compared
                ),
            )
        } else {
            BinarySignal::fail(
                "state_comparison",
                format!("{} deviations found", self.deviations.len()),
            )
        }
    }

    /// Generate human-readable report
    pub fn report(&self) -> String {
        if self.equivalent {
            return format!(
                "States equivalent: {}/{} windows matched",
                self.windows_matched, self.windows_compared
            );
        }

        let mut report = String::new();
        report.push_str(&format!(
            "State comparison FAILED: {} deviations\n\n",
            self.deviations.len()
        ));

        // Group deviations by window
        let mut global_devs: Vec<&Deviation> = Vec::new();
        let mut window_devs: std::collections::HashMap<Window, Vec<&Deviation>> =
            std::collections::HashMap::new();

        for dev in &self.deviations {
            if dev.window == 0 {
                global_devs.push(dev);
            } else {
                window_devs.entry(dev.window).or_default().push(dev);
            }
        }

        // Report global deviations
        if !global_devs.is_empty() {
            report.push_str("Global:\n");
            for dev in global_devs {
                report.push_str(&format!(
                    "  • {}: expected={}, actual={}\n",
                    dev.kind, dev.expected, dev.actual
                ));
            }
            report.push('\n');
        }

        // Report per-window deviations
        for (window, devs) in window_devs {
            report.push_str(&format!("Window {:x}:\n", window));
            for dev in devs {
                report.push_str(&format!(
                    "  • {}: expected={}, actual={}\n",
                    dev.kind, dev.expected, dev.actual
                ));
            }
            report.push('\n');
        }

        report
    }

    /// Get deviations for a specific window
    pub fn window_deviations(&self, window: Window) -> Vec<&Deviation> {
        self.deviations
            .iter()
            .filter(|d| d.window == window)
            .collect()
    }

    /// Check if there are any position deviations
    pub fn has_position_deviations(&self) -> bool {
        self.deviations
            .iter()
            .any(|d| matches!(d.kind, DeviationKind::Position { .. }))
    }

    /// Check if there are any state deviations
    pub fn has_state_deviations(&self) -> bool {
        self.deviations
            .iter()
            .any(|d| matches!(d.kind, DeviationKind::State { .. }))
    }
}

/// Find a matching window in a list by name/class/type
///
/// Since window IDs differ across X sessions, we match windows by:
/// 1. Window name (WM_NAME / _NET_WM_NAME)
/// 2. Window class (WM_CLASS)
/// 3. Window type (_NET_WM_WINDOW_TYPE)
///
/// Returns the index and reference to the matching window if found.
fn find_matching_window<'a>(
    target: &WindowState,
    candidates: &'a [WindowState],
) -> Option<(usize, &'a WindowState)> {
    // Try to match by name first (most specific)
    if let Some(ref target_name) = target.name {
        for (i, candidate) in candidates.iter().enumerate() {
            if let Some(ref cand_name) = candidate.name {
                if cand_name == target_name {
                    return Some((i, candidate));
                }
            }
        }
    }

    // Try to match by class
    if let Some(ref target_class) = target.class {
        for (i, candidate) in candidates.iter().enumerate() {
            if let Some(ref cand_class) = candidate.class {
                if cand_class == target_class {
                    return Some((i, candidate));
                }
            }
        }
    }

    // Try to match by window type + geometry hash (last resort)
    if let Some(ref target_type) = target.window_type {
        for (i, candidate) in candidates.iter().enumerate() {
            if let Some(ref cand_type) = candidate.window_type {
                if cand_type == target_type
                    && candidate.geometry.2 == target.geometry.2  // same width
                    && candidate.geometry.3 == target.geometry.3
                // same height
                {
                    return Some((i, candidate));
                }
            }
        }
    }

    None
}

/// Compare two individual windows
fn compare_windows(
    expected: &WindowState,
    actual: &WindowState,
    tolerance: &Tolerance,
) -> Vec<Deviation> {
    let mut deviations = Vec::new();
    let window = expected.id;

    // Compare position
    let dx = actual.geometry.0 - expected.geometry.0;
    let dy = actual.geometry.1 - expected.geometry.1;
    if dx.abs() > tolerance.position || dy.abs() > tolerance.position {
        deviations.push(Deviation {
            window,
            kind: DeviationKind::Position { dx, dy },
            expected: format!("({}, {})", expected.geometry.0, expected.geometry.1),
            actual: format!("({}, {})", actual.geometry.0, actual.geometry.1),
        });
    }

    // Compare size
    let dw = actual.geometry.2 as i16 - expected.geometry.2 as i16;
    let dh = actual.geometry.3 as i16 - expected.geometry.3 as i16;
    if dw.unsigned_abs() > tolerance.size || dh.unsigned_abs() > tolerance.size {
        deviations.push(Deviation {
            window,
            kind: DeviationKind::Size { dw, dh },
            expected: format!("{}x{}", expected.geometry.2, expected.geometry.3),
            actual: format!("{}x{}", actual.geometry.2, actual.geometry.3),
        });
    }

    // Compare states (filtering ignored states)
    let expected_states: std::collections::HashSet<_> = expected
        .states
        .iter()
        .filter(|s| !tolerance.ignore_states.iter().any(|i| s.contains(i)))
        .collect();
    let actual_states: std::collections::HashSet<_> = actual
        .states
        .iter()
        .filter(|s| !tolerance.ignore_states.iter().any(|i| s.contains(i)))
        .collect();

    let missing: Vec<String> = expected_states
        .difference(&actual_states)
        .map(|s| (*s).clone())
        .collect();
    let extra: Vec<String> = actual_states
        .difference(&expected_states)
        .map(|s| (*s).clone())
        .collect();

    if !missing.is_empty() || !extra.is_empty() {
        deviations.push(Deviation {
            window,
            kind: DeviationKind::State {
                missing: missing.clone(),
                extra: extra.clone(),
            },
            expected: format!("{:?}", expected.states),
            actual: format!("{:?}", actual.states),
        });
    }

    // Compare desktop
    if !tolerance.ignore_desktop && expected.desktop != actual.desktop {
        deviations.push(Deviation {
            window,
            kind: DeviationKind::Desktop {
                expected: expected.desktop.unwrap_or(0),
                actual: actual.desktop.unwrap_or(0),
            },
            expected: format!("{:?}", expected.desktop),
            actual: format!("{:?}", actual.desktop),
        });
    }

    deviations
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn make_window(id: Window, x: i16, y: i16, w: u16, h: u16) -> WindowState {
        WindowState {
            id,
            geometry: (x, y, w, h),
            frame_extents: None,
            desktop: Some(0),
            states: vec![],
            window_type: None,
            mapped: true,
            parent: 0,
            name: Some(format!("window_{:x}", id)), // Give windows names for matching
            class: None,
        }
    }

    fn make_snapshot(windows: Vec<WindowState>) -> WmStateSnapshot {
        let ids: Vec<Window> = windows.iter().map(|w| w.id).collect();
        WmStateSnapshot {
            timestamp: Instant::now(),
            windows,
            stacking_order: ids,
            active_window: None,
            current_desktop: 0,
            num_desktops: 1,
            workarea: (0, 0, 1280, 720),
            screen_size: (1280, 720),
        }
    }

    #[test]
    fn test_identical_states() {
        let win = make_window(0x1000, 100, 100, 640, 480);
        let snapshot1 = make_snapshot(vec![win.clone()]);
        let snapshot2 = make_snapshot(vec![win]);

        let result = ComparisonResult::compare(&snapshot1, &snapshot2, &Tolerance::default());
        assert!(result.equivalent);
        assert!(result.deviations.is_empty());
    }

    #[test]
    fn test_position_deviation() {
        let win1 = make_window(0x1000, 100, 100, 640, 480);
        let win2 = make_window(0x1000, 110, 105, 640, 480); // 10px X, 5px Y off

        let snapshot1 = make_snapshot(vec![win1]);
        let snapshot2 = make_snapshot(vec![win2]);

        // No tolerance - should fail
        let result = ComparisonResult::compare(&snapshot1, &snapshot2, &Tolerance::default());
        assert!(!result.equivalent);
        assert!(result.has_position_deviations());

        // With 15px tolerance - should pass
        let result =
            ComparisonResult::compare(&snapshot1, &snapshot2, &Tolerance::default().position(15));
        assert!(result.equivalent);
    }

    #[test]
    fn test_missing_window() {
        let win1 = make_window(0x1000, 100, 100, 640, 480);
        let win2 = make_window(0x2000, 200, 200, 640, 480);

        let snapshot1 = make_snapshot(vec![win1]);
        let snapshot2 = make_snapshot(vec![win2]);

        let result = ComparisonResult::compare(&snapshot1, &snapshot2, &Tolerance::default());
        assert!(!result.equivalent);

        // Should have both missing and extra window deviations
        assert!(result
            .deviations
            .iter()
            .any(|d| matches!(d.kind, DeviationKind::MissingWindow)));
        assert!(result
            .deviations
            .iter()
            .any(|d| matches!(d.kind, DeviationKind::ExtraWindow)));
    }

    #[test]
    fn test_report_generation() {
        let win1 = make_window(0x1000, 100, 100, 640, 480);
        let win2 = make_window(0x1000, 120, 100, 640, 480);

        let snapshot1 = make_snapshot(vec![win1]);
        let snapshot2 = make_snapshot(vec![win2]);

        let result = ComparisonResult::compare(&snapshot1, &snapshot2, &Tolerance::default());
        let report = result.report();

        assert!(report.contains("FAILED"));
        assert!(report.contains("position"));
    }
}
