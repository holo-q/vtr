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

use x11rb::connection::Connection;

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
    // ═══════════════════════════════════════════════════════════════════════════════
    // WINDOW LIFECYCLE
    // ═══════════════════════════════════════════════════════════════════════════════

    /// Create a test window
    CreateWindow {
        name: String,
        width: u16,
        height: u16,
    },

    /// Send EWMH close request
    Close { window: String },

    // ═══════════════════════════════════════════════════════════════════════════════
    // TIMING & CONTROL
    // ═══════════════════════════════════════════════════════════════════════════════

    /// Wait for a duration
    Wait { ms: u64 },

    /// Mark a checkpoint for state capture
    Checkpoint { name: String },

    // ═══════════════════════════════════════════════════════════════════════════════
    // WINDOW STATE (EWMH _NET_WM_STATE)
    // ═══════════════════════════════════════════════════════════════════════════════

    /// Send EWMH maximize request (_NET_WM_STATE_MAXIMIZED_*)
    Maximize { window: String },

    /// Send EWMH fullscreen request (_NET_WM_STATE_FULLSCREEN)
    Fullscreen { window: String },

    /// Minimize window (_NET_WM_STATE_HIDDEN via WM_CHANGE_STATE)
    Minimize { window: String },

    /// Restore window from minimized state (via _NET_ACTIVE_WINDOW)
    Restore { window: String },

    /// Shade window (collapse to titlebar) (_NET_WM_STATE_SHADED)
    Shade { window: String },

    /// Unshade window (expand from titlebar)
    Unshade { window: String },

    /// Set window always-on-top (_NET_WM_STATE_ABOVE)
    SetAbove { window: String },

    /// Remove always-on-top state
    UnsetAbove { window: String },

    /// Set window always-on-bottom (_NET_WM_STATE_BELOW)
    SetBelow { window: String },

    /// Remove always-on-bottom state
    UnsetBelow { window: String },

    /// Make window sticky (visible on all workspaces) (_NET_WM_STATE_STICKY)
    Stick { window: String },

    /// Remove sticky state
    Unstick { window: String },

    // ═══════════════════════════════════════════════════════════════════════════════
    // FOCUS & ACTIVATION
    // ═══════════════════════════════════════════════════════════════════════════════

    /// Activate window (give focus) via _NET_ACTIVE_WINDOW
    Activate { window: String },

    /// Cycle through windows (simulates Alt+Tab)
    CycleWindows,

    /// Cycle through windows in reverse (simulates Alt+Shift+Tab)
    CycleWindowsReverse,

    // ═══════════════════════════════════════════════════════════════════════════════
    // TILING (geometry-based, not EWMH standard)
    //
    // Tiles are calculated from workarea: the screen minus struts (panels).
    // This is the portable approach that works across WMs.
    // ═══════════════════════════════════════════════════════════════════════════════

    /// Tile window to left half of screen
    TileLeft { window: String },

    /// Tile window to right half of screen
    TileRight { window: String },

    /// Tile window to top half of screen
    TileUp { window: String },

    /// Tile window to bottom half of screen
    TileDown { window: String },

    /// Tile window to top-left quarter
    TileUpLeft { window: String },

    /// Tile window to top-right quarter
    TileUpRight { window: String },

    /// Tile window to bottom-left quarter
    TileDownLeft { window: String },

    /// Tile window to bottom-right quarter
    TileDownRight { window: String },

    // ═══════════════════════════════════════════════════════════════════════════════
    // WORKSPACES
    // ═══════════════════════════════════════════════════════════════════════════════

    /// Switch to workspace by index (0-based)
    SwitchWorkspace { index: u32 },

    /// Move window to workspace by index (0-based)
    MoveToWorkspace { window: String, index: u32 },

    // ═══════════════════════════════════════════════════════════════════════════════
    // INPUT SIMULATION
    // ═══════════════════════════════════════════════════════════════════════════════

    /// Click at coordinates
    Click { x: i16, y: i16 },

    /// Move window to position (for layout verification)
    MoveWindow { window: String, x: i16, y: i16 },

    /// Resize window (for layout verification)
    ResizeWindow { window: String, width: u16, height: u16 },
}

impl SequenceBuilder {
    /// Create a new sequence builder
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            events: Vec::new(),
        }
    }

    // ═══════════════════════════════════════════════════════════════════════════════
    // WINDOW LIFECYCLE
    // ═══════════════════════════════════════════════════════════════════════════════

    /// Add create window event
    pub fn create_window(mut self, name: impl Into<String>, width: u16, height: u16) -> Self {
        self.events.push(SequenceEvent::CreateWindow {
            name: name.into(),
            width,
            height,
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

    // ═══════════════════════════════════════════════════════════════════════════════
    // TIMING & CONTROL
    // ═══════════════════════════════════════════════════════════════════════════════

    /// Add wait event
    pub fn wait_ms(mut self, ms: u64) -> Self {
        self.events.push(SequenceEvent::Wait { ms });
        self
    }

    /// Add checkpoint for state capture
    pub fn checkpoint(mut self, name: impl Into<String>) -> Self {
        self.events.push(SequenceEvent::Checkpoint {
            name: name.into(),
        });
        self
    }

    // ═══════════════════════════════════════════════════════════════════════════════
    // WINDOW STATE
    // ═══════════════════════════════════════════════════════════════════════════════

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

    /// Add minimize event (_NET_WM_STATE_HIDDEN)
    pub fn minimize(mut self, window: impl Into<String>) -> Self {
        self.events.push(SequenceEvent::Minimize {
            window: window.into(),
        });
        self
    }

    /// Add restore event (un-minimize via _NET_ACTIVE_WINDOW)
    pub fn restore(mut self, window: impl Into<String>) -> Self {
        self.events.push(SequenceEvent::Restore {
            window: window.into(),
        });
        self
    }

    /// Add shade event (collapse to titlebar)
    pub fn shade(mut self, window: impl Into<String>) -> Self {
        self.events.push(SequenceEvent::Shade {
            window: window.into(),
        });
        self
    }

    /// Add unshade event (expand from titlebar)
    pub fn unshade(mut self, window: impl Into<String>) -> Self {
        self.events.push(SequenceEvent::Unshade {
            window: window.into(),
        });
        self
    }

    /// Add set_above event (always-on-top)
    pub fn set_above(mut self, window: impl Into<String>) -> Self {
        self.events.push(SequenceEvent::SetAbove {
            window: window.into(),
        });
        self
    }

    /// Remove always-on-top state
    pub fn unset_above(mut self, window: impl Into<String>) -> Self {
        self.events.push(SequenceEvent::UnsetAbove {
            window: window.into(),
        });
        self
    }

    /// Add set_below event (always-on-bottom)
    pub fn set_below(mut self, window: impl Into<String>) -> Self {
        self.events.push(SequenceEvent::SetBelow {
            window: window.into(),
        });
        self
    }

    /// Remove always-on-bottom state
    pub fn unset_below(mut self, window: impl Into<String>) -> Self {
        self.events.push(SequenceEvent::UnsetBelow {
            window: window.into(),
        });
        self
    }

    /// Add stick event (visible on all workspaces)
    pub fn stick(mut self, window: impl Into<String>) -> Self {
        self.events.push(SequenceEvent::Stick {
            window: window.into(),
        });
        self
    }

    /// Remove sticky state
    pub fn unstick(mut self, window: impl Into<String>) -> Self {
        self.events.push(SequenceEvent::Unstick {
            window: window.into(),
        });
        self
    }

    // ═══════════════════════════════════════════════════════════════════════════════
    // FOCUS & ACTIVATION
    // ═══════════════════════════════════════════════════════════════════════════════

    /// Add activate event (give focus)
    pub fn activate(mut self, window: impl Into<String>) -> Self {
        self.events.push(SequenceEvent::Activate {
            window: window.into(),
        });
        self
    }

    /// Cycle through windows (Alt+Tab simulation)
    pub fn cycle_windows(mut self) -> Self {
        self.events.push(SequenceEvent::CycleWindows);
        self
    }

    /// Cycle through windows in reverse (Alt+Shift+Tab simulation)
    pub fn cycle_windows_reverse(mut self) -> Self {
        self.events.push(SequenceEvent::CycleWindowsReverse);
        self
    }

    // ═══════════════════════════════════════════════════════════════════════════════
    // TILING
    // ═══════════════════════════════════════════════════════════════════════════════

    /// Tile window to left half of screen
    pub fn tile_left(mut self, window: impl Into<String>) -> Self {
        self.events.push(SequenceEvent::TileLeft {
            window: window.into(),
        });
        self
    }

    /// Tile window to right half of screen
    pub fn tile_right(mut self, window: impl Into<String>) -> Self {
        self.events.push(SequenceEvent::TileRight {
            window: window.into(),
        });
        self
    }

    /// Tile window to top half of screen
    pub fn tile_up(mut self, window: impl Into<String>) -> Self {
        self.events.push(SequenceEvent::TileUp {
            window: window.into(),
        });
        self
    }

    /// Tile window to bottom half of screen
    pub fn tile_down(mut self, window: impl Into<String>) -> Self {
        self.events.push(SequenceEvent::TileDown {
            window: window.into(),
        });
        self
    }

    /// Tile window to top-left quarter
    pub fn tile_up_left(mut self, window: impl Into<String>) -> Self {
        self.events.push(SequenceEvent::TileUpLeft {
            window: window.into(),
        });
        self
    }

    /// Tile window to top-right quarter
    pub fn tile_up_right(mut self, window: impl Into<String>) -> Self {
        self.events.push(SequenceEvent::TileUpRight {
            window: window.into(),
        });
        self
    }

    /// Tile window to bottom-left quarter
    pub fn tile_down_left(mut self, window: impl Into<String>) -> Self {
        self.events.push(SequenceEvent::TileDownLeft {
            window: window.into(),
        });
        self
    }

    /// Tile window to bottom-right quarter
    pub fn tile_down_right(mut self, window: impl Into<String>) -> Self {
        self.events.push(SequenceEvent::TileDownRight {
            window: window.into(),
        });
        self
    }

    // ═══════════════════════════════════════════════════════════════════════════════
    // WORKSPACES
    // ═══════════════════════════════════════════════════════════════════════════════

    /// Switch to workspace by index (0-based)
    pub fn switch_workspace(mut self, index: u32) -> Self {
        self.events.push(SequenceEvent::SwitchWorkspace { index });
        self
    }

    /// Move window to workspace by index (0-based)
    pub fn move_to_workspace(mut self, window: impl Into<String>, index: u32) -> Self {
        self.events.push(SequenceEvent::MoveToWorkspace {
            window: window.into(),
            index,
        });
        self
    }

    // ═══════════════════════════════════════════════════════════════════════════════
    // INPUT SIMULATION
    // ═══════════════════════════════════════════════════════════════════════════════

    /// Add click event
    pub fn click(mut self, x: i16, y: i16) -> Self {
        self.events.push(SequenceEvent::Click { x, y });
        self
    }

    /// Move window to position
    pub fn move_window(mut self, window: impl Into<String>, x: i16, y: i16) -> Self {
        self.events.push(SequenceEvent::MoveWindow {
            window: window.into(),
            x,
            y,
        });
        self
    }

    /// Resize window
    pub fn resize_window(mut self, window: impl Into<String>, width: u16, height: u16) -> Self {
        self.events.push(SequenceEvent::ResizeWindow {
            window: window.into(),
            width,
            height,
        });
        self
    }

    // ═══════════════════════════════════════════════════════════════════════════════
    // BUILD
    // ═══════════════════════════════════════════════════════════════════════════════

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

        // Get screen dimensions for tiling calculations
        let screen = wm.conn().setup().roots[0].clone();
        let screen_width = screen.width_in_pixels as u32;
        let screen_height = screen.height_in_pixels as u32;

        // Get workarea (screen minus struts) for tiling
        let (wa_x, wa_y, wa_w, wa_h) = ctx.ewmh.get_workarea(
            screen_width,
            screen_height,
        )?;

        for event in &self.events {
            match event {
                // ═══════════════════════════════════════════════════════════════════
                // WINDOW LIFECYCLE
                // ═══════════════════════════════════════════════════════════════════

                SequenceEvent::CreateWindow { name, width, height } => {
                    let mut builder = TestWindowBuilder::new(wm.conn())
                        .title(name)
                        .size(*width, *height);
                    let window = builder.create()?;
                    ctx.windows.insert(name.clone(), window);
                    ctx.wait(Duration::from_millis(100));
                }

                SequenceEvent::Close { window } => {
                    if let Some(&win_id) = ctx.windows.get(window) {
                        ctx.ewmh.close_window(win_id)?;
                        ctx.wait(Duration::from_millis(100));
                    }
                }

                // ═══════════════════════════════════════════════════════════════════
                // TIMING & CONTROL
                // ═══════════════════════════════════════════════════════════════════

                SequenceEvent::Wait { ms } => {
                    ctx.wait(Duration::from_millis(*ms));
                }

                SequenceEvent::Checkpoint { name: _ } => {
                    snapshots.push(ctx.capture_state()?);
                }

                // ═══════════════════════════════════════════════════════════════════
                // WINDOW STATE
                // ═══════════════════════════════════════════════════════════════════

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

                SequenceEvent::Minimize { window } => {
                    if let Some(&win_id) = ctx.windows.get(window) {
                        ctx.ewmh.minimize_window(win_id)?;
                        ctx.wait(Duration::from_millis(100));
                    }
                }

                SequenceEvent::Restore { window } => {
                    // Restore from minimized by activating the window
                    if let Some(&win_id) = ctx.windows.get(window) {
                        ctx.ewmh.activate_window(win_id)?;
                        ctx.wait(Duration::from_millis(100));
                    }
                }

                SequenceEvent::Shade { window } => {
                    if let Some(&win_id) = ctx.windows.get(window) {
                        ctx.ewmh.change_state(win_id, 1, "_NET_WM_STATE_SHADED")?;
                        ctx.wait(Duration::from_millis(100));
                    }
                }

                SequenceEvent::Unshade { window } => {
                    if let Some(&win_id) = ctx.windows.get(window) {
                        ctx.ewmh.change_state(win_id, 0, "_NET_WM_STATE_SHADED")?;
                        ctx.wait(Duration::from_millis(100));
                    }
                }

                SequenceEvent::SetAbove { window } => {
                    if let Some(&win_id) = ctx.windows.get(window) {
                        ctx.ewmh.change_state(win_id, 1, "_NET_WM_STATE_ABOVE")?;
                        ctx.wait(Duration::from_millis(100));
                    }
                }

                SequenceEvent::UnsetAbove { window } => {
                    if let Some(&win_id) = ctx.windows.get(window) {
                        ctx.ewmh.change_state(win_id, 0, "_NET_WM_STATE_ABOVE")?;
                        ctx.wait(Duration::from_millis(100));
                    }
                }

                SequenceEvent::SetBelow { window } => {
                    if let Some(&win_id) = ctx.windows.get(window) {
                        ctx.ewmh.change_state(win_id, 1, "_NET_WM_STATE_BELOW")?;
                        ctx.wait(Duration::from_millis(100));
                    }
                }

                SequenceEvent::UnsetBelow { window } => {
                    if let Some(&win_id) = ctx.windows.get(window) {
                        ctx.ewmh.change_state(win_id, 0, "_NET_WM_STATE_BELOW")?;
                        ctx.wait(Duration::from_millis(100));
                    }
                }

                SequenceEvent::Stick { window } => {
                    if let Some(&win_id) = ctx.windows.get(window) {
                        ctx.ewmh.change_state(win_id, 1, "_NET_WM_STATE_STICKY")?;
                        ctx.wait(Duration::from_millis(100));
                    }
                }

                SequenceEvent::Unstick { window } => {
                    if let Some(&win_id) = ctx.windows.get(window) {
                        ctx.ewmh.change_state(win_id, 0, "_NET_WM_STATE_STICKY")?;
                        ctx.wait(Duration::from_millis(100));
                    }
                }

                // ═══════════════════════════════════════════════════════════════════
                // FOCUS & ACTIVATION
                // ═══════════════════════════════════════════════════════════════════

                SequenceEvent::Activate { window } => {
                    if let Some(&win_id) = ctx.windows.get(window) {
                        ctx.ewmh.activate_window(win_id)?;
                        ctx.wait(Duration::from_millis(100));
                    }
                }

                SequenceEvent::CycleWindows => {
                    // Simulate Alt+Tab: press Alt, press Tab, release Tab, release Alt
                    let alt = ctx.input.keycode_alt()?;
                    let tab = ctx.input.keycode_tab()?;
                    ctx.input.key_combo(&[alt], tab)?;
                    ctx.wait(Duration::from_millis(100));
                }

                SequenceEvent::CycleWindowsReverse => {
                    // Simulate Alt+Shift+Tab
                    let alt = ctx.input.keycode_alt()?;
                    let shift = ctx.input.keycode_shift()?;
                    let tab = ctx.input.keycode_tab()?;
                    ctx.input.key_combo(&[alt, shift], tab)?;
                    ctx.wait(Duration::from_millis(100));
                }

                // ═══════════════════════════════════════════════════════════════════
                // TILING (geometry-based)
                //
                // Tiling is implemented via move/resize to calculated positions.
                // This is portable across WMs since EWMH doesn't define tile actions.
                // ═══════════════════════════════════════════════════════════════════

                SequenceEvent::TileLeft { window } => {
                    if let Some(&win_id) = ctx.windows.get(window) {
                        ctx.ewmh.move_resize_window(
                            win_id,
                            wa_x,
                            wa_y,
                            wa_w / 2,
                            wa_h,
                        )?;
                        ctx.wait(Duration::from_millis(100));
                    }
                }

                SequenceEvent::TileRight { window } => {
                    if let Some(&win_id) = ctx.windows.get(window) {
                        ctx.ewmh.move_resize_window(
                            win_id,
                            wa_x + (wa_w / 2) as i32,
                            wa_y,
                            wa_w / 2,
                            wa_h,
                        )?;
                        ctx.wait(Duration::from_millis(100));
                    }
                }

                SequenceEvent::TileUp { window } => {
                    if let Some(&win_id) = ctx.windows.get(window) {
                        ctx.ewmh.move_resize_window(
                            win_id,
                            wa_x,
                            wa_y,
                            wa_w,
                            wa_h / 2,
                        )?;
                        ctx.wait(Duration::from_millis(100));
                    }
                }

                SequenceEvent::TileDown { window } => {
                    if let Some(&win_id) = ctx.windows.get(window) {
                        ctx.ewmh.move_resize_window(
                            win_id,
                            wa_x,
                            wa_y + (wa_h / 2) as i32,
                            wa_w,
                            wa_h / 2,
                        )?;
                        ctx.wait(Duration::from_millis(100));
                    }
                }

                SequenceEvent::TileUpLeft { window } => {
                    if let Some(&win_id) = ctx.windows.get(window) {
                        ctx.ewmh.move_resize_window(
                            win_id,
                            wa_x,
                            wa_y,
                            wa_w / 2,
                            wa_h / 2,
                        )?;
                        ctx.wait(Duration::from_millis(100));
                    }
                }

                SequenceEvent::TileUpRight { window } => {
                    if let Some(&win_id) = ctx.windows.get(window) {
                        ctx.ewmh.move_resize_window(
                            win_id,
                            wa_x + (wa_w / 2) as i32,
                            wa_y,
                            wa_w / 2,
                            wa_h / 2,
                        )?;
                        ctx.wait(Duration::from_millis(100));
                    }
                }

                SequenceEvent::TileDownLeft { window } => {
                    if let Some(&win_id) = ctx.windows.get(window) {
                        ctx.ewmh.move_resize_window(
                            win_id,
                            wa_x,
                            wa_y + (wa_h / 2) as i32,
                            wa_w / 2,
                            wa_h / 2,
                        )?;
                        ctx.wait(Duration::from_millis(100));
                    }
                }

                SequenceEvent::TileDownRight { window } => {
                    if let Some(&win_id) = ctx.windows.get(window) {
                        ctx.ewmh.move_resize_window(
                            win_id,
                            wa_x + (wa_w / 2) as i32,
                            wa_y + (wa_h / 2) as i32,
                            wa_w / 2,
                            wa_h / 2,
                        )?;
                        ctx.wait(Duration::from_millis(100));
                    }
                }

                // ═══════════════════════════════════════════════════════════════════
                // WORKSPACES
                // ═══════════════════════════════════════════════════════════════════

                SequenceEvent::SwitchWorkspace { index } => {
                    ctx.ewmh.switch_desktop(*index)?;
                    ctx.wait(Duration::from_millis(100));
                }

                SequenceEvent::MoveToWorkspace { window, index } => {
                    if let Some(&win_id) = ctx.windows.get(window) {
                        ctx.ewmh.set_window_desktop(win_id, *index)?;
                        ctx.wait(Duration::from_millis(100));
                    }
                }

                // ═══════════════════════════════════════════════════════════════════
                // INPUT SIMULATION
                // ═══════════════════════════════════════════════════════════════════

                SequenceEvent::Click { x, y } => {
                    ctx.input.click(*x, *y, button::LEFT)?;
                    ctx.wait(Duration::from_millis(50));
                }

                SequenceEvent::MoveWindow { window, x, y } => {
                    if let Some(&win_id) = ctx.windows.get(window) {
                        // Get current size to preserve it
                        let geom = ctx.ewmh.get_geometry(win_id)?;
                        ctx.ewmh.move_resize_window(
                            win_id,
                            *x as i32,
                            *y as i32,
                            geom.width as u32,
                            geom.height as u32,
                        )?;
                        ctx.wait(Duration::from_millis(100));
                    }
                }

                SequenceEvent::ResizeWindow { window, width, height } => {
                    if let Some(&win_id) = ctx.windows.get(window) {
                        // Get current position to preserve it
                        let (px, py) = ctx.ewmh.get_position(win_id)?;
                        ctx.ewmh.move_resize_window(
                            win_id,
                            px as i32,
                            py as i32,
                            *width as u32,
                            *height as u32,
                        )?;
                        ctx.wait(Duration::from_millis(100));
                    }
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
