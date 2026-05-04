//! Test window creation and management
//!
//! Provides builders for creating test windows with proper X11 properties.
//! Windows are positioned in a cascade to avoid overlapping in click tests.

use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;
use x11rb::rust_connection::RustConnection;
use x11rb::COPY_DEPTH_FROM_PARENT;

use super::{Result, Window};

/// Default test window dimensions
const DEFAULT_WIDTH: u16 = 400;
const DEFAULT_HEIGHT: u16 = 300;

/// Cascade offset for each new window
const CASCADE_X_OFFSET: i16 = 50;
const CASCADE_Y_OFFSET: i16 = 50;

/// Test window builder
///
/// Creates windows suitable for WM integration testing with proper
/// properties set (WM_CLASS, WM_NAME, etc.)
///
/// # Example
///
/// ```text
/// let mut builder = TestWindowBuilder::new(&conn);
///
/// // Create first window at default cascade position
/// let win1 = builder.create()?;
///
/// // Create second window (automatically offset)
/// let win2 = builder.create()?;
///
/// // Create with custom position
/// let win3 = builder
///     .position(500, 200)
///     .size(800, 600)
///     .title("Custom Window")
///     .create()?;
/// ```
pub struct TestWindowBuilder<'a> {
    conn: &'a RustConnection,
    root: Window,
    screen_num: usize,

    // Cascade tracking
    next_index: u32,

    // Per-window overrides (reset after create)
    custom_x: Option<i16>,
    custom_y: Option<i16>,
    custom_width: Option<u16>,
    custom_height: Option<u16>,
    custom_title: Option<String>,
    custom_class: Option<String>,
    map_on_create: bool,
}

impl<'a> TestWindowBuilder<'a> {
    /// Create a new test window builder
    pub fn new(conn: &'a RustConnection) -> Self {
        let screen = &conn.setup().roots[0];
        Self {
            conn,
            root: screen.root,
            screen_num: 0,
            next_index: 0,
            custom_x: None,
            custom_y: None,
            custom_width: None,
            custom_height: None,
            custom_title: None,
            custom_class: None,
            map_on_create: true,
        }
    }

    /// Set custom position (overrides cascade)
    pub fn position(mut self, x: i16, y: i16) -> Self {
        self.custom_x = Some(x);
        self.custom_y = Some(y);
        self
    }

    /// Set custom size
    pub fn size(mut self, width: u16, height: u16) -> Self {
        self.custom_width = Some(width);
        self.custom_height = Some(height);
        self
    }

    /// Set window title (WM_NAME)
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.custom_title = Some(title.into());
        self
    }

    /// Set WM_CLASS
    ///
    /// Format: "instance\0class\0" (null-terminated pair)
    pub fn class(mut self, class: impl Into<String>) -> Self {
        self.custom_class = Some(class.into());
        self
    }

    /// Don't map window after creation
    ///
    /// Useful for testing window mapping behavior.
    pub fn no_map(mut self) -> Self {
        self.map_on_create = false;
        self
    }

    /// Get cascade position for next window
    fn cascade_position(&self) -> (i16, i16) {
        let x = CASCADE_X_OFFSET + (self.next_index as i16 * 50);
        let y = CASCADE_Y_OFFSET + (self.next_index as i16 * 30);
        (x, y)
    }

    /// Create the window
    pub fn create(&mut self) -> Result<Window> {
        let (cascade_x, cascade_y) = self.cascade_position();

        let x = self.custom_x.unwrap_or(cascade_x);
        let y = self.custom_y.unwrap_or(cascade_y);
        let width = self.custom_width.unwrap_or(DEFAULT_WIDTH);
        let height = self.custom_height.unwrap_or(DEFAULT_HEIGHT);
        let title = self
            .custom_title
            .take()
            .unwrap_or_else(|| format!("Test Window {}", self.next_index));
        let class = self
            .custom_class
            .take()
            .unwrap_or_else(|| "vtr-test\0VtrTest\0".to_string());

        // Generate window ID
        let window = self.conn.generate_id()?;

        // Create window
        let screen = &self.conn.setup().roots[self.screen_num];
        self.conn.create_window(
            COPY_DEPTH_FROM_PARENT,
            window,
            self.root,
            x,
            y,
            width,
            height,
            0, // border width
            WindowClass::INPUT_OUTPUT,
            screen.root_visual,
            &CreateWindowAux::new()
                .event_mask(
                    EventMask::EXPOSURE
                        | EventMask::KEY_PRESS
                        | EventMask::BUTTON_PRESS
                        | EventMask::STRUCTURE_NOTIFY,
                )
                .background_pixel(screen.white_pixel),
        )?;

        // Set WM_CLASS
        let wm_class_atom = self.conn.intern_atom(false, b"WM_CLASS")?.reply()?.atom;
        self.conn.change_property(
            PropMode::REPLACE,
            window,
            wm_class_atom,
            AtomEnum::STRING,
            8,
            class.len() as u32,
            class.as_bytes(),
        )?;

        // Set WM_NAME
        let wm_name_atom = self.conn.intern_atom(false, b"WM_NAME")?.reply()?.atom;
        self.conn.change_property(
            PropMode::REPLACE,
            window,
            wm_name_atom,
            AtomEnum::STRING,
            8,
            title.len() as u32,
            title.as_bytes(),
        )?;

        // Set _NET_WM_NAME (UTF-8)
        let net_wm_name_atom = self.conn.intern_atom(false, b"_NET_WM_NAME")?.reply()?.atom;
        let utf8_atom = self.conn.intern_atom(false, b"UTF8_STRING")?.reply()?.atom;
        self.conn.change_property(
            PropMode::REPLACE,
            window,
            net_wm_name_atom,
            utf8_atom,
            8,
            title.len() as u32,
            title.as_bytes(),
        )?;

        // Set WM_PROTOCOLS (for WM_DELETE_WINDOW)
        let wm_protocols = self.conn.intern_atom(false, b"WM_PROTOCOLS")?.reply()?.atom;
        let wm_delete_window = self
            .conn
            .intern_atom(false, b"WM_DELETE_WINDOW")?
            .reply()?
            .atom;
        self.conn.change_property(
            PropMode::REPLACE,
            window,
            wm_protocols,
            AtomEnum::ATOM,
            32,
            1,
            &wm_delete_window.to_ne_bytes(),
        )?;

        // Map window if requested
        if self.map_on_create {
            self.conn.map_window(window)?;
        }

        self.conn.flush()?;

        // Increment cascade counter
        self.next_index += 1;

        // Reset per-window overrides
        self.custom_x = None;
        self.custom_y = None;
        self.custom_width = None;
        self.custom_height = None;
        self.map_on_create = true;

        Ok(window)
    }

    /// Create multiple windows at once
    pub fn create_many(&mut self, count: u32) -> Result<Vec<Window>> {
        let mut windows = Vec::with_capacity(count as usize);
        for _ in 0..count {
            windows.push(self.create()?);
        }
        Ok(windows)
    }

    /// Reset cascade counter
    ///
    /// Next window will be positioned at (50, 50) again.
    pub fn reset_cascade(&mut self) {
        self.next_index = 0;
    }
}

/// Create a dock window (panel/taskbar)
///
/// Dock windows have special window type and strut properties that
/// affect workarea calculations.
///
/// # Example
///
/// ```text
/// // Create a 48px panel at top of screen
/// let dock = create_dock_window(&conn, DockPosition::Top, 48)?;
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DockPosition {
    Top,
    Bottom,
    Left,
    Right,
}

/// Create a dock window at the specified screen edge
pub fn create_dock_window(
    conn: &RustConnection,
    position: DockPosition,
    thickness: u16,
) -> Result<Window> {
    let screen = &conn.setup().roots[0];
    let root = screen.root;
    let screen_width = screen.width_in_pixels;
    let screen_height = screen.height_in_pixels;

    // Calculate geometry based on position
    let (x, y, width, height) = match position {
        DockPosition::Top => (0, 0, screen_width, thickness),
        DockPosition::Bottom => (
            0,
            (screen_height - thickness) as i16,
            screen_width,
            thickness,
        ),
        DockPosition::Left => (0, 0, thickness, screen_height),
        DockPosition::Right => (
            (screen_width - thickness) as i16,
            0,
            thickness,
            screen_height,
        ),
    };

    // Create window
    let window = conn.generate_id()?;
    conn.create_window(
        COPY_DEPTH_FROM_PARENT,
        window,
        root,
        x,
        y,
        width,
        height,
        0,
        WindowClass::INPUT_OUTPUT,
        screen.root_visual,
        &CreateWindowAux::new()
            .event_mask(EventMask::EXPOSURE)
            .background_pixel(screen.black_pixel),
    )?;

    // Set _NET_WM_WINDOW_TYPE = _NET_WM_WINDOW_TYPE_DOCK
    let wm_type = conn
        .intern_atom(false, b"_NET_WM_WINDOW_TYPE")?
        .reply()?
        .atom;
    let dock_type = conn
        .intern_atom(false, b"_NET_WM_WINDOW_TYPE_DOCK")?
        .reply()?
        .atom;
    conn.change_property(
        PropMode::REPLACE,
        window,
        wm_type,
        AtomEnum::ATOM,
        32,
        1,
        &dock_type.to_ne_bytes(),
    )?;

    // Set _NET_WM_STRUT (left, right, top, bottom)
    let strut = match position {
        DockPosition::Top => [0u32, 0, thickness as u32, 0],
        DockPosition::Bottom => [0, 0, 0, thickness as u32],
        DockPosition::Left => [thickness as u32, 0, 0, 0],
        DockPosition::Right => [0, thickness as u32, 0, 0],
    };

    let wm_strut = conn.intern_atom(false, b"_NET_WM_STRUT")?.reply()?.atom;
    conn.change_property(
        PropMode::REPLACE,
        window,
        wm_strut,
        AtomEnum::CARDINAL,
        32,
        4,
        bytemuck::cast_slice(&strut),
    )?;

    // Set _NET_WM_STRUT_PARTIAL (12 values)
    let strut_partial: [u32; 12] = match position {
        DockPosition::Top => [
            0,
            0,
            thickness as u32,
            0,
            0,
            0,
            0,
            0,
            0,
            screen_width as u32 - 1,
            0,
            0,
        ],
        DockPosition::Bottom => [
            0,
            0,
            0,
            thickness as u32,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            screen_width as u32 - 1,
        ],
        DockPosition::Left => [
            thickness as u32,
            0,
            0,
            0,
            0,
            screen_height as u32 - 1,
            0,
            0,
            0,
            0,
            0,
            0,
        ],
        DockPosition::Right => [
            0,
            thickness as u32,
            0,
            0,
            0,
            0,
            0,
            screen_height as u32 - 1,
            0,
            0,
            0,
            0,
        ],
    };

    let wm_strut_partial = conn
        .intern_atom(false, b"_NET_WM_STRUT_PARTIAL")?
        .reply()?
        .atom;
    conn.change_property(
        PropMode::REPLACE,
        window,
        wm_strut_partial,
        AtomEnum::CARDINAL,
        32,
        12,
        bytemuck::cast_slice(&strut_partial),
    )?;

    // Map window
    conn.map_window(window)?;
    conn.flush()?;

    Ok(window)
}

/// Destroy a window
pub fn destroy_window(conn: &RustConnection, window: Window) -> Result<()> {
    conn.destroy_window(window)?;
    conn.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cascade_positions() {
        // Can't test without connection, but verify the math
        let x1 = CASCADE_X_OFFSET + (0 * 50);
        let y1 = CASCADE_Y_OFFSET + (0 * 30);
        assert_eq!((x1, y1), (50, 50));

        let x2 = CASCADE_X_OFFSET + (1 * 50);
        let y2 = CASCADE_Y_OFFSET + (1 * 30);
        assert_eq!((x2, y2), (100, 80));
    }
}
