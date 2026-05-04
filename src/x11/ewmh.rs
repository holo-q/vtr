//! EWMH (Extended Window Manager Hints) queries
//!
//! Provides convenience methods for querying common EWMH properties
//! used in window manager testing.

use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;
use x11rb::rust_connection::RustConnection;

use super::{Result, Window};

/// EWMH property query interface
///
/// Wraps an X11 connection to provide high-level EWMH property access.
///
/// # Example
///
/// ```text
/// let ewmh = Ewmh::new(&conn);
///
/// // Get active window
/// if let Some(active) = ewmh.get_active_window()? {
///     println!("Active window: {:x}", active);
/// }
///
/// // Get stacking order
/// let stacking = ewmh.get_stacking_order()?;
/// println!("Top window: {:x}", stacking.last().unwrap());
/// ```
pub struct Ewmh<'a> {
    conn: &'a RustConnection,
    root: Window,
}

impl<'a> Ewmh<'a> {
    /// Create a new EWMH interface for the given connection
    pub fn new(conn: &'a RustConnection) -> Self {
        let root = conn.setup().roots[0].root;
        Self { conn, root }
    }

    // ═══════════════════════════════════════════════════════════════════════════════
    // ATOM INTERNING
    // ═══════════════════════════════════════════════════════════════════════════════

    /// Intern an atom (cached by X server, so repeated calls are cheap)
    fn intern_atom(&self, name: &[u8]) -> Result<Atom> {
        Ok(self.conn.intern_atom(false, name)?.reply()?.atom)
    }

    // ═══════════════════════════════════════════════════════════════════════════════
    // ROOT WINDOW PROPERTIES
    // ═══════════════════════════════════════════════════════════════════════════════

    /// Get the currently focused window (_NET_ACTIVE_WINDOW)
    ///
    /// Returns None if no window is focused or the property is not set.
    pub fn get_active_window(&self) -> Result<Option<Window>> {
        let atom = self.intern_atom(b"_NET_ACTIVE_WINDOW")?;

        let reply = self
            .conn
            .get_property(false, self.root, atom, AtomEnum::WINDOW, 0, 1)?
            .reply()?;

        if reply.value.is_empty() {
            return Ok(None);
        }

        let window = reply
            .value32()
            .and_then(|mut iter| iter.next())
            .unwrap_or(0);

        if window == 0 {
            Ok(None)
        } else {
            Ok(Some(window))
        }
    }

    /// Get client list in stacking order (_NET_CLIENT_LIST_STACKING)
    ///
    /// Returns windows from bottom to top.
    pub fn get_stacking_order(&self) -> Result<Vec<Window>> {
        let atom = self.intern_atom(b"_NET_CLIENT_LIST_STACKING")?;

        let reply = self
            .conn
            .get_property(false, self.root, atom, AtomEnum::WINDOW, 0, 1024)?
            .reply()?;

        if reply.value.is_empty() {
            return Ok(vec![]);
        }

        Ok(reply
            .value32()
            .map(|iter| iter.collect())
            .unwrap_or_default())
    }

    /// Get client list (not stacking order) (_NET_CLIENT_LIST)
    pub fn get_client_list(&self) -> Result<Vec<Window>> {
        let atom = self.intern_atom(b"_NET_CLIENT_LIST")?;

        let reply = self
            .conn
            .get_property(false, self.root, atom, AtomEnum::WINDOW, 0, 1024)?
            .reply()?;

        if reply.value.is_empty() {
            return Ok(vec![]);
        }

        Ok(reply
            .value32()
            .map(|iter| iter.collect())
            .unwrap_or_default())
    }

    /// Get current desktop number (_NET_CURRENT_DESKTOP)
    pub fn get_current_desktop(&self) -> Result<u32> {
        let atom = self.intern_atom(b"_NET_CURRENT_DESKTOP")?;

        let reply = self
            .conn
            .get_property(false, self.root, atom, AtomEnum::CARDINAL, 0, 1)?
            .reply()?;

        Ok(reply
            .value32()
            .and_then(|mut iter| iter.next())
            .unwrap_or(0))
    }

    /// Get number of desktops (_NET_NUMBER_OF_DESKTOPS)
    pub fn get_num_desktops(&self) -> Result<u32> {
        let atom = self.intern_atom(b"_NET_NUMBER_OF_DESKTOPS")?;

        let reply = self
            .conn
            .get_property(false, self.root, atom, AtomEnum::CARDINAL, 0, 1)?
            .reply()?;

        Ok(reply
            .value32()
            .and_then(|mut iter| iter.next())
            .unwrap_or(1))
    }

    /// Get workarea (_NET_WORKAREA)
    ///
    /// Returns (x, y, width, height) of the usable screen area.
    /// This is the screen area minus struts (panels, docks).
    pub fn get_workarea(
        &self,
        screen_width: u32,
        screen_height: u32,
    ) -> Result<(i32, i32, u32, u32)> {
        let atom = self.intern_atom(b"_NET_WORKAREA")?;

        let reply = self
            .conn
            .get_property(false, self.root, atom, AtomEnum::CARDINAL, 0, 4)?
            .reply()?;

        if reply.value.is_empty() {
            // No workarea set - return full screen
            return Ok((0, 0, screen_width, screen_height));
        }

        let values: Vec<u32> = reply
            .value32()
            .map(|iter| iter.collect())
            .unwrap_or_default();

        if values.len() >= 4 {
            Ok((values[0] as i32, values[1] as i32, values[2], values[3]))
        } else {
            Ok((0, 0, screen_width, screen_height))
        }
    }

    // ═══════════════════════════════════════════════════════════════════════════════
    // WINDOW PROPERTIES
    // ═══════════════════════════════════════════════════════════════════════════════

    /// Get window's desktop (_NET_WM_DESKTOP)
    ///
    /// Returns None if not set. 0xFFFFFFFF means "sticky" (all desktops).
    pub fn get_window_desktop(&self, window: Window) -> Result<Option<u32>> {
        let atom = self.intern_atom(b"_NET_WM_DESKTOP")?;

        let reply = self
            .conn
            .get_property(false, window, atom, AtomEnum::CARDINAL, 0, 1)?
            .reply()?;

        if reply.value.is_empty() {
            return Ok(None);
        }

        Ok(reply.value32().and_then(|mut iter| iter.next()))
    }

    /// Get window state atoms (_NET_WM_STATE)
    pub fn get_window_state(&self, window: Window) -> Result<Vec<Atom>> {
        let atom = self.intern_atom(b"_NET_WM_STATE")?;

        let reply = self
            .conn
            .get_property(false, window, atom, AtomEnum::ATOM, 0, 32)?
            .reply()?;

        if reply.value.is_empty() {
            return Ok(vec![]);
        }

        Ok(reply
            .value32()
            .map(|iter| iter.collect())
            .unwrap_or_default())
    }

    /// Check if window has a specific state (by atom name)
    pub fn has_state(&self, window: Window, state_name: &str) -> Result<bool> {
        let state_atom = self.intern_atom(state_name.as_bytes())?;
        let states = self.get_window_state(window)?;
        Ok(states.contains(&state_atom))
    }

    /// Get frame extents (_NET_FRAME_EXTENTS)
    ///
    /// Returns (left, right, top, bottom) border widths, or None if not set.
    pub fn get_frame_extents(&self, window: Window) -> Result<Option<(u32, u32, u32, u32)>> {
        let atom = self.intern_atom(b"_NET_FRAME_EXTENTS")?;

        let reply = self
            .conn
            .get_property(false, window, atom, AtomEnum::CARDINAL, 0, 4)?
            .reply()?;

        if reply.value.is_empty() {
            return Ok(None);
        }

        let values: Vec<u32> = reply
            .value32()
            .map(|iter| iter.collect())
            .unwrap_or_default();

        if values.len() >= 4 {
            Ok(Some((values[0], values[1], values[2], values[3])))
        } else {
            Ok(None)
        }
    }

    /// Get window type (_NET_WM_WINDOW_TYPE)
    ///
    /// Returns the list of window type atoms.
    pub fn get_window_type(&self, window: Window) -> Result<Vec<Atom>> {
        let atom = self.intern_atom(b"_NET_WM_WINDOW_TYPE")?;

        let reply = self
            .conn
            .get_property(false, window, atom, AtomEnum::ATOM, 0, 32)?
            .reply()?;

        if reply.value.is_empty() {
            return Ok(vec![]);
        }

        Ok(reply
            .value32()
            .map(|iter| iter.collect())
            .unwrap_or_default())
    }

    /// Check if window is a desktop window
    pub fn is_desktop(&self, window: Window) -> Result<bool> {
        let desktop_atom = self.intern_atom(b"_NET_WM_WINDOW_TYPE_DESKTOP")?;
        let types = self.get_window_type(window)?;
        Ok(types.contains(&desktop_atom))
    }

    /// Check if window is a dock window
    pub fn is_dock(&self, window: Window) -> Result<bool> {
        let dock_atom = self.intern_atom(b"_NET_WM_WINDOW_TYPE_DOCK")?;
        let types = self.get_window_type(window)?;
        Ok(types.contains(&dock_atom))
    }

    // ═══════════════════════════════════════════════════════════════════════════════
    // CLIENT MESSAGES
    // ═══════════════════════════════════════════════════════════════════════════════

    /// Send _NET_ACTIVE_WINDOW client message (request focus)
    pub fn activate_window(&self, window: Window) -> Result<()> {
        let atom = self.intern_atom(b"_NET_ACTIVE_WINDOW")?;

        let event = ClientMessageEvent::new(
            32,
            window,
            atom,
            ClientMessageData::from([1u32, 0, 0, 0, 0]), // source=1 (app)
        );

        self.conn.send_event(
            false,
            self.root,
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
            event,
        )?;
        self.conn.flush()?;

        Ok(())
    }

    /// Send _NET_CLOSE_WINDOW client message
    pub fn close_window(&self, window: Window) -> Result<()> {
        let atom = self.intern_atom(b"_NET_CLOSE_WINDOW")?;

        let event = ClientMessageEvent::new(
            32,
            window,
            atom,
            ClientMessageData::from([0u32, 0, 0, 0, 0]),
        );

        self.conn.send_event(
            false,
            self.root,
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
            event,
        )?;
        self.conn.flush()?;

        Ok(())
    }

    /// Send _NET_CURRENT_DESKTOP client message (switch desktop)
    pub fn switch_desktop(&self, desktop: u32) -> Result<()> {
        let atom = self.intern_atom(b"_NET_CURRENT_DESKTOP")?;

        let event = ClientMessageEvent::new(
            32,
            self.root,
            atom,
            ClientMessageData::from([desktop, 0u32, 0, 0, 0]),
        );

        self.conn.send_event(
            false,
            self.root,
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
            event,
        )?;
        self.conn.flush()?;

        Ok(())
    }

    /// Move window to a specific desktop (_NET_WM_DESKTOP)
    ///
    /// Use 0xFFFFFFFF to make the window sticky (visible on all desktops).
    pub fn set_window_desktop(&self, window: Window, desktop: u32) -> Result<()> {
        let atom = self.intern_atom(b"_NET_WM_DESKTOP")?;

        let event = ClientMessageEvent::new(
            32,
            window,
            atom,
            ClientMessageData::from([desktop, 1u32, 0, 0, 0]), // source=1 (app)
        );

        self.conn.send_event(
            false,
            self.root,
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
            event,
        )?;
        self.conn.flush()?;

        Ok(())
    }

    /// Send _NET_WM_STATE client message
    ///
    /// action: 0=remove, 1=add, 2=toggle
    pub fn change_state(&self, window: Window, action: u32, state_name: &str) -> Result<()> {
        let wm_state_atom = self.intern_atom(b"_NET_WM_STATE")?;
        let state_atom = self.intern_atom(state_name.as_bytes())?;

        let event = ClientMessageEvent::new(
            32,
            window,
            wm_state_atom,
            ClientMessageData::from([action, state_atom, 0u32, 1u32, 0u32]), // source=1 (app)
        );

        self.conn.send_event(
            false,
            self.root,
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
            event,
        )?;
        self.conn.flush()?;

        Ok(())
    }

    /// Minimize window using WM_CHANGE_STATE (IconicState)
    ///
    /// This is the ICCCM way to minimize windows. EWMH doesn't have a
    /// direct minimize action - _NET_WM_STATE_HIDDEN is set by the WM
    /// in response to this message.
    pub fn minimize_window(&self, window: Window) -> Result<()> {
        let wm_change_state = self.intern_atom(b"WM_CHANGE_STATE")?;

        // IconicState = 3 (from ICCCM)
        let event = ClientMessageEvent::new(
            32,
            window,
            wm_change_state,
            ClientMessageData::from([3u32, 0, 0, 0, 0]), // IconicState
        );

        self.conn.send_event(
            false,
            self.root,
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
            event,
        )?;
        self.conn.flush()?;

        Ok(())
    }

    /// Move and resize window using _NET_MOVERESIZE_WINDOW
    ///
    /// This is the portable way to resize windows across WMs.
    /// Gravity is NorthWest (1) by default.
    pub fn move_resize_window(
        &self,
        window: Window,
        x: i32,
        y: i32,
        width: u32,
        height: u32,
    ) -> Result<()> {
        let atom = self.intern_atom(b"_NET_MOVERESIZE_WINDOW")?;

        // Flags: gravity (bits 0-7) | x (bit 8) | y (bit 9) | width (bit 10) | height (bit 11) | source (bits 12-13)
        // gravity=1 (NorthWest), all fields present, source=1 (app)
        let flags: u32 = 1 | (1 << 8) | (1 << 9) | (1 << 10) | (1 << 11) | (1 << 12);

        let event = ClientMessageEvent::new(
            32,
            window,
            atom,
            ClientMessageData::from([flags, x as u32, y as u32, width, height]),
        );

        self.conn.send_event(
            false,
            self.root,
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
            event,
        )?;
        self.conn.flush()?;

        Ok(())
    }

    // ═══════════════════════════════════════════════════════════════════════════════
    // GEOMETRY HELPERS
    // ═══════════════════════════════════════════════════════════════════════════════

    /// Get window geometry
    pub fn get_geometry(&self, window: Window) -> Result<GetGeometryReply> {
        Ok(self.conn.get_geometry(window)?.reply()?)
    }

    /// Get window position in root coordinates
    pub fn get_position(&self, window: Window) -> Result<(i16, i16)> {
        let coords = self
            .conn
            .translate_coordinates(window, self.root, 0, 0)?
            .reply()?;
        Ok((coords.dst_x, coords.dst_y))
    }

    /// Check if window is mapped (visible)
    pub fn is_mapped(&self, window: Window) -> Result<bool> {
        let attrs = self.conn.get_window_attributes(window)?.reply()?;
        Ok(attrs.map_state == MapState::VIEWABLE)
    }

    /// Get window parent (for checking reparenting)
    pub fn get_parent(&self, window: Window) -> Result<Window> {
        let tree = self.conn.query_tree(window)?.reply()?;
        Ok(tree.parent)
    }

    /// Check if window is reparented (parent != root)
    pub fn is_reparented(&self, window: Window) -> Result<bool> {
        let parent = self.get_parent(window)?;
        Ok(parent != self.root)
    }
}

#[cfg(test)]
mod tests {
    // Note: EWMH tests require a running WM.
    // They're in the integration test suite, not here.
}
