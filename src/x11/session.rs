//! X session lifecycle management
//!
//! Provides XSession and XSessionBuilder for managing Xvfb/Xephyr processes
//! with connection-based readiness detection.

use std::process::Child;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use x11rb::rust_connection::RustConnection;

use super::backend::Backend;
use super::{Error, Result};

/// Counter for allocating unique display numbers
///
/// Starts at 99 to avoid conflict with common display numbers (:0, :1).
/// Each session increments atomically for parallel test isolation.
static DISPLAY_COUNTER: AtomicU32 = AtomicU32::new(99);

/// Default screen dimensions
const DEFAULT_WIDTH: u32 = 1280;
const DEFAULT_HEIGHT: u32 = 720;

/// Timeout for X server startup (ms)
const STARTUP_TIMEOUT_MS: u64 = 10_000;

/// Retry interval for connection attempts (ms)
const CONNECT_RETRY_MS: u64 = 25;

/// An active X11 test session
///
/// Represents a running Xvfb or Xephyr process. The session owns the process
/// and will kill it on Drop.
///
/// # Connection-Based Readiness
///
/// Unlike lock-file polling, we verify readiness by actually connecting via
/// x11rb. This guarantees the server is accepting connections when build()
/// returns.
///
/// # Isolation
///
/// Each session gets a unique display number (starting from :99) to allow
/// parallel test execution without interference.
///
/// # Example
///
/// ```text
/// let session = XSession::builder()
///     .headless()
///     .size(1920, 1080)
///     .build()?;
///
/// // Start your application
/// Command::new("my-app")
///     .env("DISPLAY", session.display())
///     .spawn()?;
///
/// // Get connection for introspection
/// let conn = session.connection()?;
/// ```
pub struct XSession {
    /// Display number (e.g., 99 for :99)
    display_num: u32,

    /// X server child process
    process: Child,

    /// Which backend we're using
    backend: Backend,

    /// Screen dimensions
    width: u32,
    height: u32,

    /// Cached X11 connection (created on first access)
    conn: Option<RustConnection>,
}

impl XSession {
    /// Create a new session builder
    pub fn builder() -> XSessionBuilder {
        XSessionBuilder::default()
    }

    /// Get the display string (e.g., ":99")
    ///
    /// Use this to set the DISPLAY environment variable for child processes.
    pub fn display(&self) -> String {
        format!(":{}", self.display_num)
    }

    /// Get the display number
    pub fn display_num(&self) -> u32 {
        self.display_num
    }

    /// Get the backend being used
    pub fn backend(&self) -> Backend {
        self.backend
    }

    /// Get screen dimensions
    pub fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    /// Get or create the X11 connection
    ///
    /// The connection is created lazily on first access and cached.
    /// All subsequent calls return the same connection.
    pub fn connection(&mut self) -> Result<&RustConnection> {
        if self.conn.is_none() {
            let (conn, _screen_num) = RustConnection::connect(Some(&self.display()))?;
            self.conn = Some(conn);
        }
        Ok(self.conn.as_ref().unwrap())
    }

    /// Take ownership of the X11 connection
    ///
    /// After calling this, connection() will create a new connection.
    /// Useful when you need to pass the connection to another component.
    pub fn take_connection(&mut self) -> Option<RustConnection> {
        self.conn.take()
    }

    /// Create a fresh X11 connection
    ///
    /// Unlike connection(), this always creates a new connection.
    /// Useful when you need multiple independent connections.
    pub fn new_connection(&self) -> Result<RustConnection> {
        let (conn, _screen_num) = RustConnection::connect(Some(&self.display()))?;
        Ok(conn)
    }

    /// Check if the X server process is still running
    pub fn is_running(&mut self) -> bool {
        matches!(self.process.try_wait(), Ok(None))
    }
}

impl Drop for XSession {
    fn drop(&mut self) {
        // Kill the X server process
        let _ = self.process.kill();
        let _ = self.process.wait();
    }
}

/// Builder for XSession
///
/// Allows configuring the X session before starting it.
///
/// # Example
///
/// ```text
/// let session = XSession::builder()
///     .headless()                    // Use Xvfb (default)
///     .size(1920, 1080)              // Custom screen size
///     .timeout(Duration::from_secs(5)) // Startup timeout
///     .build()?;
/// ```
#[derive(Debug, Clone)]
pub struct XSessionBuilder {
    backend: Option<Backend>,
    width: u32,
    height: u32,
    timeout: Duration,
}

impl Default for XSessionBuilder {
    fn default() -> Self {
        Self {
            backend: None, // Will use Backend::from_env()
            width: DEFAULT_WIDTH,
            height: DEFAULT_HEIGHT,
            timeout: Duration::from_millis(STARTUP_TIMEOUT_MS),
        }
    }
}

impl XSessionBuilder {
    /// Use headless backend (Xvfb)
    ///
    /// Preferred for automated testing and CI.
    pub fn headless(mut self) -> Self {
        self.backend = Some(Backend::Xvfb);
        self
    }

    /// Use visual backend (Xephyr)
    ///
    /// Shows a window - useful for debugging.
    pub fn visual(mut self) -> Self {
        self.backend = Some(Backend::Xephyr);
        self
    }

    /// Use a specific backend
    pub fn backend(mut self, backend: Backend) -> Self {
        self.backend = Some(backend);
        self
    }

    /// Set screen dimensions
    ///
    /// Default: 1280x720
    pub fn size(mut self, width: u32, height: u32) -> Self {
        self.width = width;
        self.height = height;
        self
    }

    /// Set startup timeout
    ///
    /// How long to wait for the X server to accept connections.
    /// Default: 10 seconds
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Build and start the X session
    ///
    /// This spawns the X server process and waits until it accepts connections.
    /// Returns an error if the backend is not available or startup times out.
    ///
    /// # Connection-Based Readiness
    ///
    /// We verify readiness by attempting to connect via x11rb in a loop,
    /// rather than checking for lock files. This guarantees the server is
    /// fully operational when this method returns.
    pub fn build(self) -> Result<XSession> {
        let backend = self.backend.unwrap_or_else(Backend::from_env);

        // Verify backend is available
        if !backend.is_available() {
            return Err(Error::BackendNotAvailable(backend.binary_name().to_string()));
        }

        // Allocate unique display number
        let display_num = DISPLAY_COUNTER.fetch_add(1, Ordering::SeqCst);
        let display_str = format!(":{}", display_num);

        // Build and spawn the X server
        let mut cmd = backend.build_command(display_num, self.width, self.height);
        let process = cmd.spawn()?;

        #[cfg(feature = "tracing")]
        tracing::debug!(
            backend = %backend,
            display = %display_str,
            size = %format!("{}x{}", self.width, self.height),
            "Spawned X server"
        );

        // Wait for X server to accept connections
        let start = Instant::now();
        loop {
            // Try to connect
            match RustConnection::connect(Some(&display_str)) {
                Ok((conn, _)) => {
                    // Connection successful - server is ready
                    // Keep this connection for reuse instead of creating a new one later

                    #[cfg(feature = "tracing")]
                    tracing::debug!(
                        elapsed_ms = start.elapsed().as_millis(),
                        "X server ready"
                    );

                    return Ok(XSession {
                        display_num,
                        process,
                        backend,
                        width: self.width,
                        height: self.height,
                        conn: Some(conn),
                    });
                }
                Err(_) => {
                    // Not ready yet - check timeout
                    if start.elapsed() > self.timeout {
                        // Timed out - kill the process and return error
                        drop(process); // Will be killed by the Drop we don't return
                        return Err(Error::StartupTimeout(self.timeout.as_millis() as u64));
                    }

                    // Wait before retry
                    thread::sleep(Duration::from_millis(CONNECT_RETRY_MS));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use x11rb::connection::Connection;

    // Note: These tests require Xvfb or Xephyr to be installed.
    // They're ignored by default; run with `cargo test -- --ignored`

    #[test]
    #[ignore = "Requires Xvfb or Xephyr"]
    fn test_session_basic() {
        let mut session = XSession::builder()
            .headless()
            .size(800, 600)
            .build()
            .expect("Failed to create session");

        assert!(session.is_running());
        assert!(session.display().starts_with(":"));

        let conn = session.connection().expect("Failed to connect");
        let screen = &conn.setup().roots[0];
        assert!(screen.width_in_pixels >= 800);
        assert!(screen.height_in_pixels >= 600);
    }

    #[test]
    #[ignore = "Requires Xvfb or Xephyr"]
    fn test_session_isolation() {
        // Create two sessions - they should have different display numbers
        let session1 = XSession::builder()
            .headless()
            .build()
            .expect("Failed to create session 1");

        let session2 = XSession::builder()
            .headless()
            .build()
            .expect("Failed to create session 2");

        assert_ne!(session1.display_num(), session2.display_num());
    }

    #[test]
    fn test_builder_defaults() {
        let builder = XSessionBuilder::default();
        assert_eq!(builder.width, DEFAULT_WIDTH);
        assert_eq!(builder.height, DEFAULT_HEIGHT);
    }

    #[test]
    fn test_builder_chain() {
        let builder = XSession::builder()
            .headless()
            .size(1920, 1080)
            .timeout(Duration::from_secs(5));

        assert_eq!(builder.backend, Some(Backend::Xvfb));
        assert_eq!(builder.width, 1920);
        assert_eq!(builder.height, 1080);
        assert_eq!(builder.timeout, Duration::from_secs(5));
    }
}
