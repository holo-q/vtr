//! Window Manager session abstraction
//!
//! Provides a unified interface for launching and controlling window managers
//! in test environments. Supports howm, xfwm4, and custom WMs.
//!
//! # Example
//!
//! ```text
//! use vtr::x11::{XSession, WmSession, WmKind};
//!
//! let x_session = XSession::builder().headless().build()?;
//!
//! // Launch howm
//! let wm = WmSession::builder()
//!     .howm()
//!     .build(&x_session)?;
//!
//! // Wait for WM to be ready
//! wm.wait_ready()?;
//!
//! // Capture state for comparison
//! let state = wm.capture_state()?;
//! ```

use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;

use super::ewmh::Ewmh;
use super::process::{find_binary, TestProcess};
use super::session::XSession;
use super::state::WmStateSnapshot;
use super::{Error, Result, RustConnection};

/// Default timeout waiting for WM to claim selection
const WM_READY_TIMEOUT: Duration = Duration::from_secs(10);

/// Polling interval for WM readiness
const POLL_INTERVAL: Duration = Duration::from_millis(50);

/// Which window manager to run
#[derive(Debug, Clone)]
pub enum WmKind {
    /// howm - the Rust WM being tested
    Howm,

    /// xfwm4 - the reference implementation
    Xfwm4,

    /// Custom WM with explicit binary and args
    Custom { binary: PathBuf, args: Vec<String> },
}

impl WmKind {
    /// Get the binary name for this WM
    fn binary_name(&self) -> &str {
        match self {
            WmKind::Howm => "howm",
            WmKind::Xfwm4 => "xfwm4",
            WmKind::Custom { binary, .. } => binary.to_str().unwrap_or("custom"),
        }
    }

    /// Get default arguments for this WM
    fn default_args(&self) -> Vec<String> {
        match self {
            WmKind::Howm => vec!["--replace".to_string()],
            WmKind::Xfwm4 => vec!["--replace".to_string()],
            WmKind::Custom { args, .. } => args.clone(),
        }
    }
}

impl std::fmt::Display for WmKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WmKind::Howm => write!(f, "howm"),
            WmKind::Xfwm4 => write!(f, "xfwm4"),
            WmKind::Custom { binary, .. } => write!(f, "custom({})", binary.display()),
        }
    }
}

/// A running window manager session
///
/// Represents a window manager process connected to an X session.
/// Provides methods for verifying the WM is ready, capturing state,
/// and interacting with the WM via EWMH.
pub struct WmSession {
    /// Which WM is running
    kind: WmKind,

    /// The underlying process
    process: TestProcess,

    /// Display string (e.g., ":99")
    display: String,

    /// X11 connection for EWMH queries
    conn: RustConnection,

    /// Root window
    root: Window,
}

impl WmSession {
    /// Create a new WM session builder
    pub fn builder() -> WmSessionBuilder {
        WmSessionBuilder::default()
    }

    /// Get the WM kind
    pub fn kind(&self) -> &WmKind {
        &self.kind
    }

    /// Get the display string
    pub fn display(&self) -> &str {
        &self.display
    }

    /// Get the X11 connection
    pub fn conn(&self) -> &RustConnection {
        &self.conn
    }

    /// Check if the WM process is still running
    pub fn is_running(&mut self) -> bool {
        self.process.is_running()
    }

    /// Get EWMH interface for querying window properties
    pub fn ewmh(&self) -> Ewmh<'_> {
        Ewmh::new(&self.conn)
    }

    /// Capture current WM state as a snapshot
    ///
    /// Queries all EWMH properties and window states to create
    /// an immutable snapshot suitable for comparison.
    pub fn capture_state(&self) -> Result<WmStateSnapshot> {
        WmStateSnapshot::capture(&self.conn, self.root)
    }

    /// Wait for the WM to be ready (claim WM_S{screen} selection)
    ///
    /// This is the definitive test that a WM is running and operational.
    /// Returns Ok(()) when ready, Err on timeout.
    pub fn wait_ready(&self) -> Result<()> {
        self.wait_ready_timeout(WM_READY_TIMEOUT)
    }

    /// Wait for WM with custom timeout
    pub fn wait_ready_timeout(&self, timeout: Duration) -> Result<()> {
        let start = Instant::now();

        // Get WM_S0 atom (WM selection for screen 0)
        let wm_s0_atom = self.conn.intern_atom(false, b"WM_S0")?.reply()?.atom;

        while start.elapsed() < timeout {
            // Check if selection owner is set
            let owner = self.conn.get_selection_owner(wm_s0_atom)?.reply()?.owner;

            if owner != 0 {
                // WM has claimed the selection - verify it's responsive
                // by checking _NET_SUPPORTING_WM_CHECK
                let supporting_atom = self
                    .conn
                    .intern_atom(false, b"_NET_SUPPORTING_WM_CHECK")?
                    .reply()?
                    .atom;

                let reply = self
                    .conn
                    .get_property(false, self.root, supporting_atom, AtomEnum::WINDOW, 0, 1)?
                    .reply()?;

                if !reply.value.is_empty() {
                    #[cfg(feature = "tracing")]
                    tracing::debug!(
                        wm = %self.kind,
                        elapsed_ms = start.elapsed().as_millis(),
                        "WM ready"
                    );
                    return Ok(());
                }
            }

            thread::sleep(POLL_INTERVAL);
        }

        Err(Error::StartupTimeout(timeout.as_millis() as u64))
    }

    /// Send SIGTERM to the WM for graceful shutdown
    #[cfg(unix)]
    pub fn terminate(&self) -> Result<()> {
        self.process.signal(libc::SIGTERM)
    }
}

impl Drop for WmSession {
    fn drop(&mut self) {
        // Process cleanup handled by TestProcess::drop
    }
}

/// Builder for WmSession
///
/// Configure WM type, paths, and startup options before launching.
#[derive(Debug, Clone, Default)]
pub struct WmSessionBuilder {
    kind: Option<WmKind>,
    config_path: Option<PathBuf>,
    theme: Option<String>,
    extra_args: Vec<String>,
    startup_delay: Option<Duration>,
    ready_timeout: Option<Duration>,
}

impl WmSessionBuilder {
    /// Use howm (the Rust WM being tested)
    pub fn howm(mut self) -> Self {
        self.kind = Some(WmKind::Howm);
        self
    }

    /// Use xfwm4 (the reference implementation)
    pub fn xfwm4(mut self) -> Self {
        self.kind = Some(WmKind::Xfwm4);
        self
    }

    /// Use a custom WM binary
    pub fn custom(mut self, binary: impl Into<PathBuf>, args: Vec<String>) -> Self {
        self.kind = Some(WmKind::Custom {
            binary: binary.into(),
            args,
        });
        self
    }

    /// Set configuration file path
    ///
    /// For howm: --config PATH
    /// For xfwm4: Uses xfconf, may need additional setup
    pub fn config(mut self, path: impl Into<PathBuf>) -> Self {
        self.config_path = Some(path.into());
        self
    }

    /// Set theme (for WMs that support it)
    pub fn theme(mut self, theme: impl Into<String>) -> Self {
        self.theme = Some(theme.into());
        self
    }

    /// Add extra command-line arguments
    pub fn arg(mut self, arg: impl Into<String>) -> Self {
        self.extra_args.push(arg.into());
        self
    }

    /// Set startup delay before checking readiness
    pub fn startup_delay(mut self, delay: Duration) -> Self {
        self.startup_delay = Some(delay);
        self
    }

    /// Set timeout for WM readiness check
    pub fn ready_timeout(mut self, timeout: Duration) -> Self {
        self.ready_timeout = Some(timeout);
        self
    }

    /// Build and start the WM session
    ///
    /// Spawns the WM process and waits for it to claim the WM selection.
    pub fn build(self, x_session: &XSession) -> Result<WmSession> {
        let kind = self.kind.unwrap_or(WmKind::Howm);
        let display = x_session.display();

        // Find the binary
        let binary = match &kind {
            WmKind::Howm => {
                find_binary("howm").ok_or_else(|| Error::WmNotFound("howm".to_string()))?
            }
            WmKind::Xfwm4 => {
                find_binary("xfwm4").ok_or_else(|| Error::WmNotFound("xfwm4".to_string()))?
            }
            WmKind::Custom { binary, .. } => binary.to_string_lossy().into_owned(),
        };

        // Build arguments
        let mut args = kind.default_args();

        // Add config path if specified
        if let Some(ref config) = self.config_path {
            match &kind {
                WmKind::Howm => {
                    args.push("--config".to_string());
                    args.push(config.to_string_lossy().into_owned());
                }
                WmKind::Xfwm4 => {
                    // xfwm4 uses xfconf, config path handling is different
                    // For testing, we might use --sm-client-disable and other flags
                    args.push("--sm-client-disable".to_string());
                }
                WmKind::Custom { .. } => {
                    // Custom WMs handle their own config
                }
            }
        }

        // Add theme if specified
        if let Some(ref theme) = self.theme {
            match &kind {
                WmKind::Xfwm4 => {
                    args.push(format!("--theme={}", theme));
                }
                _ => {
                    // howm and custom WMs may not have theme args
                }
            }
        }

        // Add extra args
        args.extend(self.extra_args);

        // Convert args to &str for TestProcess
        let args_refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();

        // Spawn the process
        let startup_delay = self.startup_delay.unwrap_or(Duration::from_millis(200));
        let process = TestProcess::spawn(&binary, &args_refs)
            .env("DISPLAY", &display)
            .startup_delay(startup_delay)
            .start()?;

        #[cfg(feature = "tracing")]
        tracing::debug!(
            wm = %kind,
            binary = %binary,
            display = %display,
            "Spawned WM process"
        );

        // Connect to X server
        let (conn, screen_num) = RustConnection::connect(Some(&display))?;
        let root = conn.setup().roots[screen_num].root;

        let mut session = WmSession {
            kind,
            process,
            display,
            conn,
            root,
        };

        // Wait for WM to be ready
        let ready_timeout = self.ready_timeout.unwrap_or(WM_READY_TIMEOUT);
        session.wait_ready_timeout(ready_timeout)?;

        // Verify process is still running after readiness check
        if !session.is_running() {
            return Err(Error::WmCrashed(session.kind.to_string()));
        }

        Ok(session)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_wm_kind_display() {
        assert_eq!(format!("{}", WmKind::Howm), "howm");
        assert_eq!(format!("{}", WmKind::Xfwm4), "xfwm4");
    }

    #[test]
    fn test_builder_chain() {
        let builder = WmSession::builder()
            .howm()
            .config("/tmp/test-config.toml")
            .arg("--debug")
            .startup_delay(Duration::from_secs(1));

        assert!(builder.kind.is_some());
        assert!(builder.config_path.is_some());
        assert_eq!(builder.extra_args.len(), 1);
    }
}
