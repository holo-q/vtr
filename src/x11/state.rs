//! WM state snapshot capture
//!
//! Captures complete window manager state at a point in time for comparison.
//! This includes all managed windows, their properties, stacking order, focus,
//! and desktop configuration.
//!
//! # Example
//!
//! ```text
//! let snapshot = WmStateSnapshot::capture(&conn, root)?;
//!
//! // Query windows
//! println!("Active: {:?}", snapshot.active_window);
//! println!("Windows: {}", snapshot.windows.len());
//!
//! // Find specific window
//! if let Some(win) = snapshot.find_window(|w| w.states.contains(&"_NET_WM_STATE_MAXIMIZED_VERT".to_string())) {
//!     println!("Found maximized window: {:x}", win.id);
//! }
//! ```

use std::time::Instant;

use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;

use super::{Result, RustConnection, Window};

/// Complete window manager state at a point in time
///
/// An immutable snapshot of all WM-managed state, suitable for
/// comparison between WM implementations or across time.
#[derive(Debug, Clone)]
pub struct WmStateSnapshot {
    /// When this snapshot was captured
    pub timestamp: Instant,

    /// All managed windows with their properties
    pub windows: Vec<WindowState>,

    /// Windows in stacking order (bottom to top)
    pub stacking_order: Vec<Window>,

    /// Currently focused window (None if no focus)
    pub active_window: Option<Window>,

    /// Current desktop/workspace number
    pub current_desktop: u32,

    /// Total number of desktops
    pub num_desktops: u32,

    /// Workarea (x, y, width, height) - usable area minus struts
    pub workarea: (i32, i32, u32, u32),

    /// Screen dimensions for reference
    pub screen_size: (u32, u32),
}

/// State of a single managed window
#[derive(Debug, Clone)]
pub struct WindowState {
    /// X11 window ID
    pub id: Window,

    /// Window geometry (x, y, width, height) in root coordinates
    pub geometry: (i16, i16, u16, u16),

    /// Frame extents (left, right, top, bottom) if set
    pub frame_extents: Option<(u32, u32, u32, u32)>,

    /// Desktop this window is on (0xFFFFFFFF = sticky)
    pub desktop: Option<u32>,

    /// Active state atoms (e.g., "_NET_WM_STATE_MAXIMIZED_HORZ")
    pub states: Vec<String>,

    /// Window type (e.g., "_NET_WM_WINDOW_TYPE_NORMAL")
    pub window_type: Option<String>,

    /// Whether window is mapped (visible)
    pub mapped: bool,

    /// Parent window (frame if reparented, root otherwise)
    pub parent: Window,

    /// Window name (WM_NAME or _NET_WM_NAME)
    pub name: Option<String>,

    /// Window class (WM_CLASS)
    pub class: Option<String>,
}

impl WmStateSnapshot {
    /// Capture current WM state from X server
    ///
    /// Queries all relevant EWMH properties and window states.
    pub fn capture(conn: &RustConnection, root: Window) -> Result<Self> {
        let timestamp = Instant::now();

        // Get screen info
        let screen = &conn.setup().roots[0];
        let screen_size = (
            screen.width_in_pixels as u32,
            screen.height_in_pixels as u32,
        );

        // Intern atoms we'll need
        let atoms = Atoms::intern(conn)?;

        // Get root window properties
        let active_window = get_active_window(conn, root, &atoms)?;
        let stacking_order = get_stacking_order(conn, root, &atoms)?;
        let current_desktop = get_current_desktop(conn, root, &atoms)?;
        let num_desktops = get_num_desktops(conn, root, &atoms)?;
        let workarea = get_workarea(conn, root, &atoms, screen_size)?;

        // Get client list
        let client_list = get_client_list(conn, root, &atoms)?;

        // Capture each window's state
        let mut windows = Vec::with_capacity(client_list.len());
        for window_id in client_list {
            if let Ok(state) = capture_window_state(conn, root, window_id, &atoms) {
                windows.push(state);
            }
        }

        Ok(WmStateSnapshot {
            timestamp,
            windows,
            stacking_order,
            active_window,
            current_desktop,
            num_desktops,
            workarea,
            screen_size,
        })
    }

    /// Find a window by predicate
    pub fn find_window<F>(&self, pred: F) -> Option<&WindowState>
    where
        F: Fn(&WindowState) -> bool,
    {
        self.windows.iter().find(|w| pred(w))
    }

    /// Find a window by ID
    pub fn get_window(&self, id: Window) -> Option<&WindowState> {
        self.windows.iter().find(|w| w.id == id)
    }

    /// Get the topmost window in stacking order
    pub fn top_window(&self) -> Option<&WindowState> {
        self.stacking_order
            .last()
            .and_then(|id| self.get_window(*id))
    }

    /// Get windows on a specific desktop
    pub fn windows_on_desktop(&self, desktop: u32) -> Vec<&WindowState> {
        self.windows
            .iter()
            .filter(|w| w.desktop == Some(desktop) || w.desktop == Some(0xFFFFFFFF))
            .collect()
    }

    /// Check if a window has a specific state
    pub fn window_has_state(&self, id: Window, state: &str) -> bool {
        self.get_window(id)
            .map(|w| w.states.iter().any(|s| s == state))
            .unwrap_or(false)
    }
}

impl WindowState {
    /// Check if this window is maximized (both directions)
    pub fn is_maximized(&self) -> bool {
        self.states.iter().any(|s| s.contains("MAXIMIZED_VERT"))
            && self.states.iter().any(|s| s.contains("MAXIMIZED_HORZ"))
    }

    /// Check if this window is fullscreen
    pub fn is_fullscreen(&self) -> bool {
        self.states.iter().any(|s| s.contains("FULLSCREEN"))
    }

    /// Check if this window is minimized/hidden
    pub fn is_minimized(&self) -> bool {
        self.states.iter().any(|s| s.contains("HIDDEN"))
    }

    /// Check if this window is sticky (on all desktops)
    pub fn is_sticky(&self) -> bool {
        self.desktop == Some(0xFFFFFFFF) || self.states.iter().any(|s| s.contains("STICKY"))
    }

    /// Get content area (geometry minus frame extents)
    pub fn content_geometry(&self) -> (i16, i16, u16, u16) {
        if let Some((left, right, top, bottom)) = self.frame_extents {
            (
                self.geometry.0 + left as i16,
                self.geometry.1 + top as i16,
                self.geometry.2.saturating_sub((left + right) as u16),
                self.geometry.3.saturating_sub((top + bottom) as u16),
            )
        } else {
            self.geometry
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════════════
// ATOM CACHING
// ═══════════════════════════════════════════════════════════════════════════════

/// Cached atom values for efficient property queries
struct Atoms {
    net_active_window: Atom,
    net_client_list: Atom,
    net_client_list_stacking: Atom,
    net_current_desktop: Atom,
    net_number_of_desktops: Atom,
    net_workarea: Atom,
    net_wm_desktop: Atom,
    net_wm_state: Atom,
    net_wm_window_type: Atom,
    net_frame_extents: Atom,
    net_wm_name: Atom,
    wm_name: Atom,
    wm_class: Atom,
    utf8_string: Atom,
}

impl Atoms {
    fn intern(conn: &RustConnection) -> Result<Self> {
        Ok(Self {
            net_active_window: intern(conn, b"_NET_ACTIVE_WINDOW")?,
            net_client_list: intern(conn, b"_NET_CLIENT_LIST")?,
            net_client_list_stacking: intern(conn, b"_NET_CLIENT_LIST_STACKING")?,
            net_current_desktop: intern(conn, b"_NET_CURRENT_DESKTOP")?,
            net_number_of_desktops: intern(conn, b"_NET_NUMBER_OF_DESKTOPS")?,
            net_workarea: intern(conn, b"_NET_WORKAREA")?,
            net_wm_desktop: intern(conn, b"_NET_WM_DESKTOP")?,
            net_wm_state: intern(conn, b"_NET_WM_STATE")?,
            net_wm_window_type: intern(conn, b"_NET_WM_WINDOW_TYPE")?,
            net_frame_extents: intern(conn, b"_NET_FRAME_EXTENTS")?,
            net_wm_name: intern(conn, b"_NET_WM_NAME")?,
            wm_name: intern(conn, b"WM_NAME")?,
            wm_class: intern(conn, b"WM_CLASS")?,
            utf8_string: intern(conn, b"UTF8_STRING")?,
        })
    }
}

fn intern(conn: &RustConnection, name: &[u8]) -> Result<Atom> {
    Ok(conn.intern_atom(false, name)?.reply()?.atom)
}

// ═══════════════════════════════════════════════════════════════════════════════
// ROOT PROPERTY QUERIES
// ═══════════════════════════════════════════════════════════════════════════════

fn get_active_window(conn: &RustConnection, root: Window, atoms: &Atoms) -> Result<Option<Window>> {
    let reply = conn
        .get_property(false, root, atoms.net_active_window, AtomEnum::WINDOW, 0, 1)?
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

fn get_stacking_order(conn: &RustConnection, root: Window, atoms: &Atoms) -> Result<Vec<Window>> {
    let reply = conn
        .get_property(
            false,
            root,
            atoms.net_client_list_stacking,
            AtomEnum::WINDOW,
            0,
            1024,
        )?
        .reply()?;

    if reply.value.is_empty() {
        return Ok(vec![]);
    }

    Ok(reply
        .value32()
        .map(|iter| iter.collect())
        .unwrap_or_default())
}

fn get_client_list(conn: &RustConnection, root: Window, atoms: &Atoms) -> Result<Vec<Window>> {
    let reply = conn
        .get_property(
            false,
            root,
            atoms.net_client_list,
            AtomEnum::WINDOW,
            0,
            1024,
        )?
        .reply()?;

    if reply.value.is_empty() {
        return Ok(vec![]);
    }

    Ok(reply
        .value32()
        .map(|iter| iter.collect())
        .unwrap_or_default())
}

fn get_current_desktop(conn: &RustConnection, root: Window, atoms: &Atoms) -> Result<u32> {
    let reply = conn
        .get_property(
            false,
            root,
            atoms.net_current_desktop,
            AtomEnum::CARDINAL,
            0,
            1,
        )?
        .reply()?;

    Ok(reply
        .value32()
        .and_then(|mut iter| iter.next())
        .unwrap_or(0))
}

fn get_num_desktops(conn: &RustConnection, root: Window, atoms: &Atoms) -> Result<u32> {
    let reply = conn
        .get_property(
            false,
            root,
            atoms.net_number_of_desktops,
            AtomEnum::CARDINAL,
            0,
            1,
        )?
        .reply()?;

    Ok(reply
        .value32()
        .and_then(|mut iter| iter.next())
        .unwrap_or(1))
}

fn get_workarea(
    conn: &RustConnection,
    root: Window,
    atoms: &Atoms,
    screen_size: (u32, u32),
) -> Result<(i32, i32, u32, u32)> {
    let reply = conn
        .get_property(false, root, atoms.net_workarea, AtomEnum::CARDINAL, 0, 4)?
        .reply()?;

    if reply.value.is_empty() {
        return Ok((0, 0, screen_size.0, screen_size.1));
    }

    let values: Vec<u32> = reply
        .value32()
        .map(|iter| iter.collect())
        .unwrap_or_default();

    if values.len() >= 4 {
        Ok((values[0] as i32, values[1] as i32, values[2], values[3]))
    } else {
        Ok((0, 0, screen_size.0, screen_size.1))
    }
}

// ═══════════════════════════════════════════════════════════════════════════════
// WINDOW STATE CAPTURE
// ═══════════════════════════════════════════════════════════════════════════════

fn capture_window_state(
    conn: &RustConnection,
    root: Window,
    window: Window,
    atoms: &Atoms,
) -> Result<WindowState> {
    // Get geometry
    let geom = conn.get_geometry(window)?.reply()?;

    // Translate to root coordinates
    let coords = conn.translate_coordinates(window, root, 0, 0)?.reply()?;

    // Get window attributes for map state
    let attrs = conn.get_window_attributes(window)?.reply()?;
    let mapped = attrs.map_state == MapState::VIEWABLE;

    // Get parent
    let tree = conn.query_tree(window)?.reply()?;
    let parent = tree.parent;

    // Get desktop
    let desktop = get_window_desktop(conn, window, atoms)?;

    // Get states
    let states = get_window_states(conn, window, atoms)?;

    // Get window type
    let window_type = get_window_type(conn, window, atoms)?;

    // Get frame extents
    let frame_extents = get_frame_extents(conn, window, atoms)?;

    // Get name
    let name = get_window_name(conn, window, atoms)?;

    // Get class
    let class = get_window_class(conn, window, atoms)?;

    Ok(WindowState {
        id: window,
        geometry: (coords.dst_x, coords.dst_y, geom.width, geom.height),
        frame_extents,
        desktop,
        states,
        window_type,
        mapped,
        parent,
        name,
        class,
    })
}

fn get_window_desktop(conn: &RustConnection, window: Window, atoms: &Atoms) -> Result<Option<u32>> {
    let reply = conn
        .get_property(
            false,
            window,
            atoms.net_wm_desktop,
            AtomEnum::CARDINAL,
            0,
            1,
        )?
        .reply()?;

    if reply.value.is_empty() {
        return Ok(None);
    }

    Ok(reply.value32().and_then(|mut iter| iter.next()))
}

fn get_window_states(conn: &RustConnection, window: Window, atoms: &Atoms) -> Result<Vec<String>> {
    let reply = conn
        .get_property(false, window, atoms.net_wm_state, AtomEnum::ATOM, 0, 32)?
        .reply()?;

    if reply.value.is_empty() {
        return Ok(vec![]);
    }

    let atom_ids: Vec<Atom> = reply
        .value32()
        .map(|iter| iter.collect())
        .unwrap_or_default();

    // Resolve atom names
    let mut names = Vec::with_capacity(atom_ids.len());
    for atom_id in atom_ids {
        if let Ok(reply) = conn.get_atom_name(atom_id)?.reply() {
            names.push(String::from_utf8_lossy(&reply.name).into_owned());
        }
    }

    Ok(names)
}

fn get_window_type(conn: &RustConnection, window: Window, atoms: &Atoms) -> Result<Option<String>> {
    let reply = conn
        .get_property(
            false,
            window,
            atoms.net_wm_window_type,
            AtomEnum::ATOM,
            0,
            1,
        )?
        .reply()?;

    if reply.value.is_empty() {
        return Ok(None);
    }

    let type_atom = reply.value32().and_then(|mut iter| iter.next());

    if let Some(atom_id) = type_atom {
        if let Ok(reply) = conn.get_atom_name(atom_id)?.reply() {
            return Ok(Some(String::from_utf8_lossy(&reply.name).into_owned()));
        }
    }

    Ok(None)
}

fn get_frame_extents(
    conn: &RustConnection,
    window: Window,
    atoms: &Atoms,
) -> Result<Option<(u32, u32, u32, u32)>> {
    let reply = conn
        .get_property(
            false,
            window,
            atoms.net_frame_extents,
            AtomEnum::CARDINAL,
            0,
            4,
        )?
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

fn get_window_name(conn: &RustConnection, window: Window, atoms: &Atoms) -> Result<Option<String>> {
    // Try _NET_WM_NAME first (UTF-8)
    let reply = conn
        .get_property(false, window, atoms.net_wm_name, atoms.utf8_string, 0, 256)?
        .reply()?;

    if !reply.value.is_empty() {
        return Ok(Some(String::from_utf8_lossy(&reply.value).into_owned()));
    }

    // Fall back to WM_NAME
    let reply = conn
        .get_property(false, window, atoms.wm_name, AtomEnum::STRING, 0, 256)?
        .reply()?;

    if !reply.value.is_empty() {
        return Ok(Some(String::from_utf8_lossy(&reply.value).into_owned()));
    }

    Ok(None)
}

fn get_window_class(
    conn: &RustConnection,
    window: Window,
    atoms: &Atoms,
) -> Result<Option<String>> {
    let reply = conn
        .get_property(false, window, atoms.wm_class, AtomEnum::STRING, 0, 256)?
        .reply()?;

    if !reply.value.is_empty() {
        // WM_CLASS contains instance\0class\0
        // Return the class part (after first null)
        let parts: Vec<&[u8]> = reply.value.split(|&b| b == 0).collect();
        if parts.len() >= 2 {
            return Ok(Some(String::from_utf8_lossy(parts[1]).into_owned()));
        } else if !parts.is_empty() {
            return Ok(Some(String::from_utf8_lossy(parts[0]).into_owned()));
        }
    }

    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_window_state_helpers() {
        let state = WindowState {
            id: 0x1000,
            geometry: (100, 100, 640, 480),
            frame_extents: Some((2, 2, 24, 2)),
            desktop: Some(0),
            states: vec![
                "_NET_WM_STATE_MAXIMIZED_VERT".to_string(),
                "_NET_WM_STATE_MAXIMIZED_HORZ".to_string(),
            ],
            window_type: Some("_NET_WM_WINDOW_TYPE_NORMAL".to_string()),
            mapped: true,
            parent: 0x2000,
            name: Some("Test Window".to_string()),
            class: Some("test".to_string()),
        };

        assert!(state.is_maximized());
        assert!(!state.is_fullscreen());
        assert!(!state.is_minimized());

        // Check content geometry calculation
        let content = state.content_geometry();
        assert_eq!(content, (102, 124, 636, 454));
    }

    #[test]
    fn test_sticky_detection() {
        let sticky_desktop = WindowState {
            id: 0x1000,
            geometry: (0, 0, 100, 100),
            frame_extents: None,
            desktop: Some(0xFFFFFFFF),
            states: vec![],
            window_type: None,
            mapped: true,
            parent: 0,
            name: None,
            class: None,
        };

        let sticky_state = WindowState {
            id: 0x1001,
            geometry: (0, 0, 100, 100),
            frame_extents: None,
            desktop: Some(0),
            states: vec!["_NET_WM_STATE_STICKY".to_string()],
            window_type: None,
            mapped: true,
            parent: 0,
            name: None,
            class: None,
        };

        assert!(sticky_desktop.is_sticky());
        assert!(sticky_state.is_sticky());
    }
}
