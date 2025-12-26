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
//!
//! # Differential Testing
//!
//! For comparing window manager behavior, use the `wm` and `state` modules:
//!
//! ```text
//! use vtr::x11::{XSession, WmSession, WmStateSnapshot};
//!
//! // Launch WM
//! let x = XSession::builder().headless().build()?;
//! let wm = WmSession::builder().howm().build(&x)?;
//!
//! // Capture and compare states
//! let state = wm.capture_state()?;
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
mod wm;
mod state;
mod compare;
mod differential;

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

// Window manager session management (differential testing)
pub use wm::{WmKind, WmSession, WmSessionBuilder};
pub use state::{WmStateSnapshot, WindowState};
pub use compare::{ComparisonResult, Deviation, DeviationKind, Tolerance};
pub use differential::{
    run_differential, run_against_reference, run_sequence_differential,
    DifferentialContext, SequenceBuilder, SequenceEvent, TestSequence,
};

// Re-export x11rb types
pub use x11rb::protocol::xproto::{Atom, Window};
pub use x11rb::rust_connection::RustConnection;
