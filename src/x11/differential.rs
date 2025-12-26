//! Differential testing utilities
//!
//! Provides macros and functions for A/B testing between window managers.
//! Run the same test sequence on both WMs and compare results.
//!
//! # Example
//!
//! ```text
//! use vtr::x11::{differential_test, SequenceBuilder, Tolerance};
//!
//! // Define a test sequence
//! let sequence = SequenceBuilder::new("maximize_test")
//!     .create_window("test", 640, 480)
//!     .wait_ms(200)
//!     .checkpoint("initial")
//!     .maximize("test")
//!     .wait_ms(200)
//!     .checkpoint("maximized")
//!     .build();
//!
//! // Run on both WMs and compare
//! differential_test!("test_maximize", sequence);
//! ```

use std::time::Duration;

use super::compare::{ComparisonResult, Tolerance};
use super::session::XSession;
use super::wm::WmSession;
use super::state::WmStateSnapshot;
use super::input::Input;
use super::ewmh::Ewmh;
use super::{Result, Window};

/// Run a test function on both xfwm4 and howm, compare results
///
/// This is the core differential testing function. It:
/// 1. Launches xfwm4 and runs the test
/// 2. Launches howm and runs the same test
/// 3. Compares the resulting states
/// 4. Returns the comparison result
///
/// # Arguments
///
/// * `test_fn` - Function that performs the test actions
/// * `tolerance` - How strictly to compare states
///
/// # Example
///
/// ```text
/// let result = run_differential(
///     |session, wm| {
///         // Create window, manipulate it, etc.
///         wm.capture_state()
///     },
///     Tolerance::relaxed(),
/// )?;
///
/// assert!(result.equivalent, "States should match:\n{}", result.report());
/// ```
pub fn run_differential<F>(test_fn: F, tolerance: Tolerance) -> Result<ComparisonResult>
where
    F: Fn(&XSession, &WmSession) -> Result<WmStateSnapshot>,
{
    // Run on xfwm4 (reference)
    let xfwm4_state = {
        let session = XSession::builder().headless().build()?;
        let wm = WmSession::builder()
            .xfwm4()
            .build(&session)?;
        test_fn(&session, &wm)?
    };

    // Run on howm (test subject)
    let howm_state = {
        let session = XSession::builder().headless().build()?;
        let wm = WmSession::builder()
            .howm()
            .build(&session)?;
        test_fn(&session, &wm)?
    };

    // Compare states
    Ok(ComparisonResult::compare(&xfwm4_state, &howm_state, &tolerance))
}

/// Run differential test against a single WM kind
///
/// Useful for testing only howm against a captured reference state.
pub fn run_against_reference<F>(
    test_fn: F,
    reference_state: &WmStateSnapshot,
    tolerance: Tolerance,
) -> Result<ComparisonResult>
where
    F: Fn(&XSession, &WmSession) -> Result<WmStateSnapshot>,
{
    let howm_state = {
        let session = XSession::builder().headless().build()?;
        let wm = WmSession::builder()
            .howm()
            .build(&session)?;
        test_fn(&session, &wm)?
    };

    Ok(ComparisonResult::compare(reference_state, &howm_state, &tolerance))
}

/// Context passed to differential test functions
///
/// Provides access to all testing infrastructure.
pub struct DifferentialContext<'a> {
    /// The X session
    pub session: &'a XSession,

    /// The window manager session
    pub wm: &'a WmSession,

    /// Input simulation
    pub input: Input<'a>,

    /// EWMH queries
    pub ewmh: Ewmh<'a>,

    /// Created test windows (name -> id)
    pub windows: std::collections::HashMap<String, Window>,
}

impl<'a> DifferentialContext<'a> {
    /// Create context from session and WM
    pub fn new(session: &'a XSession, wm: &'a WmSession) -> Result<Self> {
        let input = Input::new(wm.conn());
        let ewmh = wm.ewmh();

        Ok(Self {
            session,
            wm,
            input,
            ewmh,
            windows: std::collections::HashMap::new(),
        })
    }

    /// Capture current state
    pub fn capture_state(&self) -> Result<WmStateSnapshot> {
        self.wm.capture_state()
    }

    /// Wait for a duration
    pub fn wait(&self, duration: Duration) {
        std::thread::sleep(duration);
    }

    /// Wait for window state to change
    pub fn wait_for_state(&self, window: Window, state: &str) -> Result<bool> {
        let ewmh = &self.ewmh;
        super::sync::wait_for_with_interval(
            Duration::from_secs(5),
            Duration::from_millis(50),
            || {
                Ok(ewmh.has_state(window, state).unwrap_or(false))
            },
        )
    }
}

/// Builder for test sequences
///
/// Constructs a sequence of events to replay on WMs.
/// More ergonomic than writing raw TestEvent lists.
#[derive(Debug, Clone, Default)]
pub struct SequenceBuilder {
    name: String,
    events: Vec<SequenceEvent>,
}

/// An event in a test sequence
#[derive(Debug, Clone)]
pub enum SequenceEvent {
    /// Create a test window
    CreateWindow {
        name: String,
        width: u16,
        height: u16,
    },

    /// Wait for a duration
    Wait { ms: u64 },

    /// Send EWMH maximize request
    Maximize { window: String },

    /// Send EWMH fullscreen request
    Fullscreen { window: String },

    /// Send EWMH close request
    Close { window: String },

    /// Click at coordinates
    Click { x: i16, y: i16 },

    /// Mark a checkpoint for state capture
    Checkpoint { name: String },
}

impl SequenceBuilder {
    /// Create a new sequence builder
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            events: Vec::new(),
        }
    }

    /// Add create window event
    pub fn create_window(mut self, name: impl Into<String>, width: u16, height: u16) -> Self {
        self.events.push(SequenceEvent::CreateWindow {
            name: name.into(),
            width,
            height,
        });
        self
    }

    /// Add wait event
    pub fn wait_ms(mut self, ms: u64) -> Self {
        self.events.push(SequenceEvent::Wait { ms });
        self
    }

    /// Add maximize event
    pub fn maximize(mut self, window: impl Into<String>) -> Self {
        self.events.push(SequenceEvent::Maximize {
            window: window.into(),
        });
        self
    }

    /// Add fullscreen event
    pub fn fullscreen(mut self, window: impl Into<String>) -> Self {
        self.events.push(SequenceEvent::Fullscreen {
            window: window.into(),
        });
        self
    }

    /// Add close event
    pub fn close(mut self, window: impl Into<String>) -> Self {
        self.events.push(SequenceEvent::Close {
            window: window.into(),
        });
        self
    }

    /// Add click event
    pub fn click(mut self, x: i16, y: i16) -> Self {
        self.events.push(SequenceEvent::Click { x, y });
        self
    }

    /// Add checkpoint for state capture
    pub fn checkpoint(mut self, name: impl Into<String>) -> Self {
        self.events.push(SequenceEvent::Checkpoint {
            name: name.into(),
        });
        self
    }

    /// Build the sequence
    pub fn build(self) -> TestSequence {
        TestSequence {
            name: self.name,
            events: self.events,
        }
    }
}

/// A complete test sequence
#[derive(Debug, Clone)]
pub struct TestSequence {
    /// Sequence name
    pub name: String,

    /// Events to execute
    pub events: Vec<SequenceEvent>,
}

impl TestSequence {
    /// Execute this sequence on a WM session
    ///
    /// Returns state snapshots captured at each checkpoint.
    pub fn execute(&self, session: &XSession, wm: &WmSession) -> Result<Vec<WmStateSnapshot>> {
        use super::window::TestWindowBuilder;
        use super::input::button;

        let mut ctx = DifferentialContext::new(session, wm)?;
        let mut snapshots = Vec::new();

        for event in &self.events {
            match event {
                SequenceEvent::CreateWindow { name, width, height } => {
                    let mut builder = TestWindowBuilder::new(wm.conn())
                        .title(name)
                        .size(*width, *height);
                    let window = builder.create()?;
                    ctx.windows.insert(name.clone(), window);
                    // Wait for WM to process
                    ctx.wait(Duration::from_millis(100));
                }

                SequenceEvent::Wait { ms } => {
                    ctx.wait(Duration::from_millis(*ms));
                }

                SequenceEvent::Maximize { window } => {
                    if let Some(&win_id) = ctx.windows.get(window) {
                        ctx.ewmh.change_state(win_id, 1, "_NET_WM_STATE_MAXIMIZED_VERT")?;
                        ctx.ewmh.change_state(win_id, 1, "_NET_WM_STATE_MAXIMIZED_HORZ")?;
                        ctx.wait(Duration::from_millis(100));
                    }
                }

                SequenceEvent::Fullscreen { window } => {
                    if let Some(&win_id) = ctx.windows.get(window) {
                        ctx.ewmh.change_state(win_id, 1, "_NET_WM_STATE_FULLSCREEN")?;
                        ctx.wait(Duration::from_millis(100));
                    }
                }

                SequenceEvent::Close { window } => {
                    if let Some(&win_id) = ctx.windows.get(window) {
                        ctx.ewmh.close_window(win_id)?;
                        ctx.wait(Duration::from_millis(100));
                    }
                }

                SequenceEvent::Click { x, y } => {
                    ctx.input.click(*x, *y, button::LEFT)?;
                    ctx.wait(Duration::from_millis(50));
                }

                SequenceEvent::Checkpoint { name: _ } => {
                    snapshots.push(ctx.capture_state()?);
                }
            }
        }

        Ok(snapshots)
    }
}

/// Run a test sequence on both WMs and compare all checkpoints
pub fn run_sequence_differential(
    sequence: &TestSequence,
    tolerance: &Tolerance,
) -> Result<Vec<ComparisonResult>> {
    // Run on xfwm4
    let xfwm4_states = {
        let session = XSession::builder().headless().build()?;
        let wm = WmSession::builder().xfwm4().build(&session)?;
        sequence.execute(&session, &wm)?
    };

    // Run on howm
    let howm_states = {
        let session = XSession::builder().headless().build()?;
        let wm = WmSession::builder().howm().build(&session)?;
        sequence.execute(&session, &wm)?
    };

    // Compare each checkpoint
    let mut results = Vec::new();
    for (expected, actual) in xfwm4_states.iter().zip(&howm_states) {
        results.push(ComparisonResult::compare(expected, actual, tolerance));
    }

    Ok(results)
}

/// Macro for defining differential tests
///
/// Creates a test function that runs the same sequence on both WMs.
///
/// # Example
///
/// ```text
/// differential_test!(
///     test_basic_window,
///     SequenceBuilder::new("basic")
///         .create_window("test", 640, 480)
///         .wait_ms(200)
///         .checkpoint("created")
///         .build()
/// );
/// ```
#[macro_export]
macro_rules! differential_test {
    ($name:ident, $sequence:expr) => {
        #[test]
        fn $name() {
            use $crate::x11::{run_sequence_differential, Tolerance, TestCollector, TestResult};

            let sequence = $sequence;
            let tolerance = Tolerance::relaxed();

            let results = run_sequence_differential(&sequence, &tolerance)
                .expect("Failed to run differential test");

            let mut collector = $crate::TestCollector::new(stringify!($name));
            let mut all_passed = true;

            for (i, result) in results.iter().enumerate() {
                if result.equivalent {
                    collector = collector.add($crate::TestResult::pass(
                        format!("checkpoint_{}", i),
                        format!("{}/{} windows matched", result.windows_matched, result.windows_compared),
                    ));
                } else {
                    collector = collector.add($crate::TestResult::fail(
                        format!("checkpoint_{}", i),
                        result.report(),
                    ));
                    all_passed = false;
                }
            }

            let results = collector.finish();
            results.print();

            assert!(all_passed, "Differential test failed - see output above");
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sequence_builder() {
        let sequence = SequenceBuilder::new("test")
            .create_window("win1", 640, 480)
            .wait_ms(100)
            .maximize("win1")
            .checkpoint("after_maximize")
            .build();

        assert_eq!(sequence.name, "test");
        assert_eq!(sequence.events.len(), 4);
    }
}
