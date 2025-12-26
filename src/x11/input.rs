//! XTEST synthetic input
//!
//! Provides synthetic mouse and keyboard input via the XTEST extension.
//! Used for testing window manager interactions like click-to-focus,
//! titlebar buttons, drag operations, and keyboard shortcuts.

use std::thread;
use std::time::Duration;

use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;
use x11rb::protocol::xtest;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use super::{Error, Result};

// X11 event type constants for XTEST fake_input
const KEY_PRESS: u8 = 2;
const KEY_RELEASE: u8 = 3;
const BUTTON_PRESS: u8 = 4;
const BUTTON_RELEASE: u8 = 5;
const MOTION_NOTIFY: u8 = 6;

/// Mouse button constants
#[allow(dead_code)]
pub mod button {
    /// Left mouse button (button 1)
    pub const LEFT: u8 = 1;
    /// Middle mouse button (button 2)
    pub const MIDDLE: u8 = 2;
    /// Right mouse button (button 3)
    pub const RIGHT: u8 = 3;
    /// Scroll wheel up (button 4)
    pub const SCROLL_UP: u8 = 4;
    /// Scroll wheel down (button 5)
    pub const SCROLL_DOWN: u8 = 5;
}

/// XTEST synthetic input interface
///
/// Wraps an X11 connection to provide high-level input injection methods.
/// All coordinates are root-relative (absolute screen coordinates).
///
/// # Thread Safety
///
/// Input operations are not atomic - if multiple threads inject input
/// simultaneously, the results are undefined. Use synchronization if needed.
///
/// # Timing
///
/// Methods include appropriate delays between operations to ensure the
/// X server and window manager have time to process events. You may need
/// additional sync() calls for complex sequences.
///
/// # Example
///
/// ```text
/// let input = Input::new(&conn);
///
/// // Click at (100, 200)
/// input.click(100, 200, button::LEFT)?;
///
/// // Drag from (100, 200) to (300, 400)
/// input.drag((100, 200), (300, 400), button::LEFT)?;
///
/// // Press Alt+Tab
/// input.key_combo(&[input.keycode_alt()?], input.keycode_tab()?)?;
/// ```
pub struct Input<'a> {
    conn: &'a RustConnection,
    root: Window,
}

impl<'a> Input<'a> {
    /// Create a new Input interface for the given connection
    pub fn new(conn: &'a RustConnection) -> Self {
        let root = conn.setup().roots[0].root;
        Self { conn, root }
    }

    // ═══════════════════════════════════════════════════════════════════════════════
    // POINTER INPUT
    // ═══════════════════════════════════════════════════════════════════════════════

    /// Move the pointer to absolute coordinates
    pub fn move_to(&self, x: i16, y: i16) -> Result<()> {
        xtest::fake_input(self.conn, MOTION_NOTIFY, 0, 0, self.root, x, y, 0)?;
        self.conn.flush()?;
        Ok(())
    }

    /// Press a mouse button at the current pointer position
    pub fn button_press(&self, button: u8) -> Result<()> {
        xtest::fake_input(self.conn, BUTTON_PRESS, button, 0, self.root, 0, 0, 0)?;
        self.conn.flush()?;
        Ok(())
    }

    /// Release a mouse button at the current pointer position
    pub fn button_release(&self, button: u8) -> Result<()> {
        xtest::fake_input(self.conn, BUTTON_RELEASE, button, 0, self.root, 0, 0, 0)?;
        self.conn.flush()?;
        Ok(())
    }

    /// Press a mouse button at specific coordinates
    pub fn button_press_at(&self, x: i16, y: i16, button: u8) -> Result<()> {
        self.move_to(x, y)?;
        thread::sleep(Duration::from_millis(10));
        self.button_press(button)
    }

    /// Release a mouse button at specific coordinates
    pub fn button_release_at(&self, x: i16, y: i16, button: u8) -> Result<()> {
        self.move_to(x, y)?;
        thread::sleep(Duration::from_millis(10));
        self.button_release(button)
    }

    /// Click at coordinates (press + release)
    ///
    /// Includes appropriate delays for WM processing.
    pub fn click(&self, x: i16, y: i16, button: u8) -> Result<()> {
        self.button_press_at(x, y, button)?;
        thread::sleep(Duration::from_millis(50));
        self.button_release_at(x, y, button)?;
        thread::sleep(Duration::from_millis(100));
        Ok(())
    }

    /// Double-click at coordinates
    ///
    /// Two clicks with 50ms between them (within typical double-click threshold).
    pub fn double_click(&self, x: i16, y: i16, button: u8) -> Result<()> {
        self.click(x, y, button)?;
        thread::sleep(Duration::from_millis(50));
        self.click(x, y, button)?;
        Ok(())
    }

    /// Drag from one position to another
    ///
    /// Moves in steps for smoother drag detection by WMs.
    pub fn drag(&self, from: (i16, i16), to: (i16, i16), button: u8) -> Result<()> {
        let (from_x, from_y) = from;
        let (to_x, to_y) = to;

        // Press at start
        self.button_press_at(from_x, from_y, button)?;
        thread::sleep(Duration::from_millis(50));

        // Move in steps
        let steps = 10;
        for i in 1..=steps {
            let x = from_x + ((to_x - from_x) * i / steps);
            let y = from_y + ((to_y - from_y) * i / steps);
            self.move_to(x, y)?;
            thread::sleep(Duration::from_millis(10));
        }

        // Release at end
        self.button_release_at(to_x, to_y, button)?;
        thread::sleep(Duration::from_millis(100));

        Ok(())
    }

    // ═══════════════════════════════════════════════════════════════════════════════
    // KEYBOARD INPUT
    // ═══════════════════════════════════════════════════════════════════════════════

    /// Press a key (by keycode)
    pub fn key_press(&self, keycode: u8) -> Result<()> {
        xtest::fake_input(self.conn, KEY_PRESS, keycode, 0, self.root, 0, 0, 0)?;
        self.conn.flush()?;
        Ok(())
    }

    /// Release a key (by keycode)
    pub fn key_release(&self, keycode: u8) -> Result<()> {
        xtest::fake_input(self.conn, KEY_RELEASE, keycode, 0, self.root, 0, 0, 0)?;
        self.conn.flush()?;
        Ok(())
    }

    /// Press and release a key
    pub fn key(&self, keycode: u8) -> Result<()> {
        self.key_press(keycode)?;
        thread::sleep(Duration::from_millis(50));
        self.key_release(keycode)?;
        thread::sleep(Duration::from_millis(50));
        Ok(())
    }

    /// Press a key combination (modifiers + key)
    ///
    /// Modifiers are pressed in order, key is pressed/released, then
    /// modifiers are released in reverse order.
    ///
    /// # Example
    ///
    /// ```text
    /// // Press Alt+Tab
    /// input.key_combo(&[input.keycode_alt()?], input.keycode_tab()?)?;
    ///
    /// // Press Ctrl+Shift+S
    /// input.key_combo(
    ///     &[input.keycode_control()?, input.keycode_shift()?],
    ///     input.keycode_char('s')?
    /// )?;
    /// ```
    pub fn key_combo(&self, modifiers: &[u8], key: u8) -> Result<()> {
        // Press modifiers
        for &m in modifiers {
            self.key_press(m)?;
            thread::sleep(Duration::from_millis(10));
        }

        // Press and release key
        self.key_press(key)?;
        thread::sleep(Duration::from_millis(50));
        self.key_release(key)?;

        // Release modifiers in reverse
        for &m in modifiers.iter().rev() {
            self.key_release(m)?;
            thread::sleep(Duration::from_millis(10));
        }

        thread::sleep(Duration::from_millis(100));
        Ok(())
    }

    // ═══════════════════════════════════════════════════════════════════════════════
    // KEYCODE HELPERS
    // ═══════════════════════════════════════════════════════════════════════════════

    /// Get keycode for a keysym
    ///
    /// Returns the first keycode that produces this keysym.
    pub fn keysym_to_keycode(&self, keysym: u32) -> Result<Option<u8>> {
        let setup = self.conn.setup();
        let min_keycode = setup.min_keycode;
        let max_keycode = setup.max_keycode;

        let mapping = self
            .conn
            .get_keyboard_mapping(min_keycode, max_keycode - min_keycode + 1)?
            .reply()?;

        let keysyms_per_keycode = mapping.keysyms_per_keycode as usize;

        for keycode in min_keycode..=max_keycode {
            let offset = ((keycode - min_keycode) as usize) * keysyms_per_keycode;
            for i in 0..keysyms_per_keycode {
                if mapping.keysyms.get(offset + i) == Some(&keysym) {
                    return Ok(Some(keycode));
                }
            }
        }

        Ok(None)
    }

    /// Keycode for Super/Meta (Windows key)
    pub fn keycode_super(&self) -> Result<u8> {
        self.keysym_to_keycode(0xffeb)? // Super_L
            .ok_or(Error::InvalidKeycode(0))
    }

    /// Keycode for Alt
    pub fn keycode_alt(&self) -> Result<u8> {
        self.keysym_to_keycode(0xffe9)? // Alt_L
            .ok_or(Error::InvalidKeycode(0))
    }

    /// Keycode for Control
    pub fn keycode_control(&self) -> Result<u8> {
        self.keysym_to_keycode(0xffe3)? // Control_L
            .ok_or(Error::InvalidKeycode(0))
    }

    /// Keycode for Shift
    pub fn keycode_shift(&self) -> Result<u8> {
        self.keysym_to_keycode(0xffe1)? // Shift_L
            .ok_or(Error::InvalidKeycode(0))
    }

    /// Keycode for Escape
    pub fn keycode_escape(&self) -> Result<u8> {
        self.keysym_to_keycode(0xff1b)? // Escape
            .ok_or(Error::InvalidKeycode(0))
    }

    /// Keycode for Tab
    pub fn keycode_tab(&self) -> Result<u8> {
        self.keysym_to_keycode(0xff09)? // Tab
            .ok_or(Error::InvalidKeycode(0))
    }

    /// Keycode for Return/Enter
    pub fn keycode_return(&self) -> Result<u8> {
        self.keysym_to_keycode(0xff0d)? // Return
            .ok_or(Error::InvalidKeycode(0))
    }

    /// Keycode for Backspace
    pub fn keycode_backspace(&self) -> Result<u8> {
        self.keysym_to_keycode(0xff08)? // BackSpace
            .ok_or(Error::InvalidKeycode(0))
    }

    /// Keycode for Delete
    pub fn keycode_delete(&self) -> Result<u8> {
        self.keysym_to_keycode(0xffff)? // Delete
            .ok_or(Error::InvalidKeycode(0))
    }

    /// Keycode for Left arrow
    pub fn keycode_left(&self) -> Result<u8> {
        self.keysym_to_keycode(0xff51)? // Left
            .ok_or(Error::InvalidKeycode(0))
    }

    /// Keycode for Right arrow
    pub fn keycode_right(&self) -> Result<u8> {
        self.keysym_to_keycode(0xff53)? // Right
            .ok_or(Error::InvalidKeycode(0))
    }

    /// Keycode for Up arrow
    pub fn keycode_up(&self) -> Result<u8> {
        self.keysym_to_keycode(0xff52)? // Up
            .ok_or(Error::InvalidKeycode(0))
    }

    /// Keycode for Down arrow
    pub fn keycode_down(&self) -> Result<u8> {
        self.keysym_to_keycode(0xff54)? // Down
            .ok_or(Error::InvalidKeycode(0))
    }

    /// Keycode for F1-F12
    pub fn keycode_f(&self, n: u8) -> Result<u8> {
        if n < 1 || n > 12 {
            return Err(Error::InvalidKeycode(n));
        }
        // F1 = 0xffbe, F2 = 0xffbf, ... F12 = 0xffc9
        self.keysym_to_keycode(0xffbe + (n - 1) as u32)?
            .ok_or(Error::InvalidKeycode(n))
    }

    /// Keycode for a character (a-z, 0-9, etc.)
    pub fn keycode_char(&self, c: char) -> Result<u8> {
        let keysym = c as u32;
        self.keysym_to_keycode(keysym)?
            .ok_or(Error::InvalidKeycode(c as u8))
    }

    // ═══════════════════════════════════════════════════════════════════════════════
    // SYNC
    // ═══════════════════════════════════════════════════════════════════════════════

    /// Synchronize with X server
    ///
    /// Flushes pending requests and waits for the server to process them.
    /// Call this after input sequences to ensure the WM has processed events.
    pub fn sync(&self) -> Result<()> {
        self.conn.sync()?;
        thread::sleep(Duration::from_millis(50));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Note: Most Input tests require a running X server.
    // They're in the integration test suite, not here.

    #[test]
    fn test_button_constants() {
        assert_eq!(button::LEFT, 1);
        assert_eq!(button::MIDDLE, 2);
        assert_eq!(button::RIGHT, 3);
    }
}
