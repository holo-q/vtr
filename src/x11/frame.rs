//! Window frame and decoration helpers
//!
//! WMs typically reparent client windows into frame windows that contain
//! titlebars, borders, and window buttons. This module provides helpers
//! for working with frame windows in tests.
//!
//! # Frame Detection
//!
//! When a WM reparents a client window, the tree looks like:
//!
//! ```text
//! root
//!   └── frame (created by WM)
//!         └── client (your test window)
//! ```
//!
//! The frame window contains the titlebar and decorations. To click
//! on titlebar buttons, you need the frame's geometry.

use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;
use x11rb::rust_connection::RustConnection;

use super::{Result, Window};

/// Frame detection and decoration helpers
///
/// Provides utilities for finding frame windows and calculating
/// button positions in WM titlebars.
pub struct Frame<'a> {
    conn: &'a RustConnection,
    root: Window,
}

impl<'a> Frame<'a> {
    /// Create a new Frame helper
    pub fn new(conn: &'a RustConnection) -> Self {
        let root = conn.setup().roots[0].root;
        Self { conn, root }
    }

    /// Find the frame window for a client
    ///
    /// Walks up the window tree from client to find the direct child
    /// of root (the frame). Returns None if window is not reparented
    /// (parent == root).
    ///
    /// # Example
    ///
    /// ```text
    /// let frame_helper = Frame::new(&conn);
    ///
    /// // Get the frame window
    /// if let Some(frame) = frame_helper.find_frame_for_client(client_win)? {
    ///     let geom = conn.get_geometry(frame)?.reply()?;
    ///     println!("Frame at ({}, {}) size {}x{}", geom.x, geom.y, geom.width, geom.height);
    /// }
    /// ```
    pub fn find_frame_for_client(&self, client: Window) -> Result<Option<Window>> {
        let mut current = client;

        loop {
            let tree = self.conn.query_tree(current)?.reply()?;
            let parent = tree.parent;

            if parent == self.root {
                // current is a direct child of root
                if current == client {
                    // Client is not reparented
                    return Ok(None);
                }
                return Ok(Some(current));
            }

            if parent == 0 {
                // Shouldn't happen, but bail
                return Ok(None);
            }

            current = parent;
        }
    }

    /// Get the frame window or the client itself if not reparented
    pub fn get_frame_or_client(&self, client: Window) -> Result<Window> {
        Ok(self.find_frame_for_client(client)?.unwrap_or(client))
    }

    /// Check if a window has decorations (is reparented with a frame)
    pub fn has_decorations(&self, client: Window) -> Result<bool> {
        Ok(self.find_frame_for_client(client)?.is_some())
    }

    /// Get frame geometry
    ///
    /// Returns (x, y, width, height) of the frame window.
    pub fn get_frame_geometry(&self, client: Window) -> Result<Option<FrameGeometry>> {
        let frame = match self.find_frame_for_client(client)? {
            Some(f) => f,
            None => return Ok(None),
        };

        let geom = self.conn.get_geometry(frame)?.reply()?;

        // Get client geometry to calculate titlebar height
        let client_geom = self.conn.get_geometry(client)?.reply()?;

        // Client position within frame gives us border and titlebar size
        let client_in_frame = self
            .conn
            .translate_coordinates(client, frame, 0, 0)?
            .reply()?;

        Ok(Some(FrameGeometry {
            frame,
            x: geom.x,
            y: geom.y,
            width: geom.width,
            height: geom.height,
            border_left: client_in_frame.dst_x as u16,
            border_right: geom
                .width
                .saturating_sub(client_geom.width + client_in_frame.dst_x as u16),
            titlebar_height: client_in_frame.dst_y as u16,
            border_bottom: geom
                .height
                .saturating_sub(client_geom.height + client_in_frame.dst_y as u16),
        }))
    }

    /// Get titlebar height
    ///
    /// Returns the height of the titlebar (distance from frame top to client top).
    pub fn get_titlebar_height(&self, client: Window) -> Result<Option<u16>> {
        Ok(self.get_frame_geometry(client)?.map(|g| g.titlebar_height))
    }

    /// Translate client coordinates to root coordinates
    ///
    /// Useful for clicking on specific parts of the client window.
    pub fn client_to_root(&self, client: Window, x: i16, y: i16) -> Result<(i16, i16)> {
        let coords = self
            .conn
            .translate_coordinates(client, self.root, x, y)?
            .reply()?;
        Ok((coords.dst_x, coords.dst_y))
    }

    /// Get center of client window in root coordinates
    pub fn get_client_center(&self, client: Window) -> Result<(i16, i16)> {
        let geom = self.conn.get_geometry(client)?.reply()?;
        let center_x = geom.width as i16 / 2;
        let center_y = geom.height as i16 / 2;
        self.client_to_root(client, center_x, center_y)
    }
}

/// Frame geometry with decoration sizes
#[derive(Debug, Clone, Copy)]
pub struct FrameGeometry {
    /// The frame window ID
    pub frame: Window,
    /// Frame X position (root coordinates)
    pub x: i16,
    /// Frame Y position (root coordinates)
    pub y: i16,
    /// Total frame width
    pub width: u16,
    /// Total frame height
    pub height: u16,
    /// Left border width
    pub border_left: u16,
    /// Right border width
    pub border_right: u16,
    /// Titlebar height
    pub titlebar_height: u16,
    /// Bottom border height
    pub border_bottom: u16,
}

impl FrameGeometry {
    /// Get titlebar center in root coordinates
    pub fn titlebar_center(&self) -> (i16, i16) {
        let x = self.x + (self.width as i16 / 2);
        let y = self.y + (self.titlebar_height as i16 / 2);
        (x, y)
    }
}

/// Button layout for WM titlebars
///
/// Different WMs have different button layouts (left/right placement,
/// button order). This struct describes the layout to calculate
/// button positions.
///
/// # Example
///
/// ```text
/// // XFWM4-style: buttons on right, order is minimize, maximize, close
/// let layout = ButtonLayout::right()
///     .button_size(18)
///     .button_spacing(4)
///     .margin(6);
///
/// // Get close button position
/// let close_pos = layout.close_button_position(&frame_geom);
/// input.click(close_pos.0, close_pos.1, button::LEFT)?;
/// ```
#[derive(Debug, Clone)]
pub struct ButtonLayout {
    /// Button size (width = height, assumed square)
    pub button_size: u16,
    /// Spacing between buttons
    pub button_spacing: u16,
    /// Margin from frame edge to first button
    pub margin: u16,
    /// Buttons on left side (false = right)
    pub buttons_on_left: bool,
    /// Button order from edge inward (close is typically outermost)
    /// Default: [Close, Maximize, Minimize] for right-side buttons
    /// For left-side (Mac style): [Close, Minimize, Maximize]
    pub button_order: ButtonOrder,
}

/// Button order in titlebar (from outer edge inward)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ButtonOrder {
    /// Close, Maximize, Minimize (typical Windows/XFCE)
    CloseMaxMin,
    /// Close, Minimize, Maximize (Mac-style)
    CloseMinMax,
    /// Minimize, Maximize, Close
    MinMaxClose,
}

impl Default for ButtonLayout {
    fn default() -> Self {
        Self::right()
    }
}

impl ButtonLayout {
    /// Standard right-side button layout (Windows/XFCE style)
    pub fn right() -> Self {
        Self {
            button_size: 18,
            button_spacing: 4,
            margin: 6,
            buttons_on_left: false,
            button_order: ButtonOrder::CloseMaxMin,
        }
    }

    /// Left-side button layout (Mac style)
    pub fn left() -> Self {
        Self {
            button_size: 14,
            button_spacing: 8,
            margin: 8,
            buttons_on_left: true,
            button_order: ButtonOrder::CloseMinMax,
        }
    }

    /// Set button size
    pub fn button_size(mut self, size: u16) -> Self {
        self.button_size = size;
        self
    }

    /// Set spacing between buttons
    pub fn button_spacing(mut self, spacing: u16) -> Self {
        self.button_spacing = spacing;
        self
    }

    /// Set margin from frame edge
    pub fn margin(mut self, margin: u16) -> Self {
        self.margin = margin;
        self
    }

    /// Set button order
    pub fn button_order(mut self, order: ButtonOrder) -> Self {
        self.button_order = order;
        self
    }

    /// Calculate button center position
    ///
    /// button_index: 0 = outermost (closest to edge), 1 = next, 2 = innermost
    fn button_position(&self, frame_geom: &FrameGeometry, button_index: u8) -> (i16, i16) {
        let button_offset = self.margin
            + (button_index as u16 * (self.button_size + self.button_spacing))
            + (self.button_size / 2);

        let x = if self.buttons_on_left {
            frame_geom.x + button_offset as i16
        } else {
            frame_geom.x + frame_geom.width as i16 - button_offset as i16
        };

        // Vertically centered in titlebar
        let y = frame_geom.y + (frame_geom.titlebar_height as i16 / 2);

        (x, y)
    }

    /// Get close button center position
    pub fn close_button_position(&self, frame_geom: &FrameGeometry) -> (i16, i16) {
        let index = match self.button_order {
            ButtonOrder::CloseMaxMin | ButtonOrder::CloseMinMax => 0,
            ButtonOrder::MinMaxClose => 2,
        };
        self.button_position(frame_geom, index)
    }

    /// Get maximize button center position
    pub fn maximize_button_position(&self, frame_geom: &FrameGeometry) -> (i16, i16) {
        let index = match self.button_order {
            ButtonOrder::CloseMaxMin | ButtonOrder::MinMaxClose => 1,
            ButtonOrder::CloseMinMax => 2,
        };
        self.button_position(frame_geom, index)
    }

    /// Get minimize button center position
    pub fn minimize_button_position(&self, frame_geom: &FrameGeometry) -> (i16, i16) {
        let index = match self.button_order {
            ButtonOrder::CloseMaxMin => 2,
            ButtonOrder::CloseMinMax | ButtonOrder::MinMaxClose => 1,
        };
        self.button_position(frame_geom, index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_button_layout_right() {
        let layout = ButtonLayout::right()
            .button_size(18)
            .button_spacing(4)
            .margin(6);

        // Mock frame geometry at (100, 100) 500x300
        let geom = FrameGeometry {
            frame: 0,
            x: 100,
            y: 100,
            width: 500,
            height: 300,
            border_left: 4,
            border_right: 4,
            titlebar_height: 26,
            border_bottom: 4,
        };

        // Close button should be rightmost
        // margin=6, button_size=18 -> center at 6 + 9 = 15 from right edge
        let close = layout.close_button_position(&geom);
        assert_eq!(close.0, 100 + 500 - 15); // 585
        assert_eq!(close.1, 100 + 13); // centered in 26px titlebar
    }

    #[test]
    fn test_button_layout_left() {
        let layout = ButtonLayout::left();

        let geom = FrameGeometry {
            frame: 0,
            x: 50,
            y: 50,
            width: 400,
            height: 250,
            border_left: 1,
            border_right: 1,
            titlebar_height: 22,
            border_bottom: 1,
        };

        // Close button should be leftmost
        let close = layout.close_button_position(&geom);
        // margin=8, button_size=14 -> center at 8 + 7 = 15 from left edge
        assert_eq!(close.0, 50 + 15);
    }
}
