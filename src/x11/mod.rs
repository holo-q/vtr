//! X11 testing infrastructure
//!
//! Provides Xvfb/Xephyr session management, synthetic input,
//! EWMH queries, and test window creation for X11 integration testing.
//!
//! # Feature Gate
//!
//! This module requires the `x11` feature:
//! ```toml
//! [dependencies]
//! vtr = { version = "0.1", features = ["x11"] }
//! ```

mod error;
mod backend;
mod session;
mod input;
mod ewmh;
mod sync;
mod window;
mod process;
mod sandbox;
mod frame;

pub use error::{Error, Result};
pub use backend::Backend;
pub use session::{XSession, XSessionBuilder};
pub use input::{button, Input};
pub use ewmh::Ewmh;
pub use sync::{wait_for, wait_for_count, wait_for_value, wait_for_with_interval, retry_until, Sync};
pub use window::{create_dock_window, destroy_window, DockPosition, TestWindowBuilder};
pub use process::{find_binary, wait_for_exit, ProcessState, TestProcess, TestProcessBuilder};
pub use sandbox::{apply_env, restore_env, Sandbox};
pub use frame::{Frame, FrameGeometry, ButtonLayout, ButtonOrder};

// Re-export x11rb types
pub use x11rb::protocol::xproto::{Atom, Window};
pub use x11rb::rust_connection::RustConnection;
