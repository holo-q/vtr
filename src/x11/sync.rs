//! Synchronization and polling utilities
//!
//! Provides helpers for waiting on X11 state changes with timeouts.
//! Essential for integration testing where timing is unpredictable.

use std::thread;
use std::time::{Duration, Instant};

use x11rb::connection::Connection;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

use super::Result;

/// Default poll interval for wait_for loops
const DEFAULT_POLL_INTERVAL: Duration = Duration::from_millis(50);

/// Synchronization utilities for X11 testing
pub struct Sync<'a> {
    conn: &'a RustConnection,
}

impl<'a> Sync<'a> {
    /// Create a new Sync interface for the given connection
    pub fn new(conn: &'a RustConnection) -> Self {
        Self { conn }
    }

    /// Flush pending requests and wait for server to process
    ///
    /// This ensures all previous operations have been handled by the
    /// X server before continuing. The 50ms sleep gives window managers
    /// time to react to changes.
    pub fn sync(&self) -> Result<()> {
        self.conn.sync()?;
        thread::sleep(Duration::from_millis(50));
        Ok(())
    }

    /// Sync with custom delay
    ///
    /// Use longer delays for operations that need more WM processing time.
    pub fn sync_with_delay(&self, delay: Duration) -> Result<()> {
        self.conn.sync()?;
        thread::sleep(delay);
        Ok(())
    }

    /// Flush without waiting
    ///
    /// Just ensures requests are sent, doesn't wait for processing.
    pub fn flush(&self) -> Result<()> {
        self.conn.flush()?;
        Ok(())
    }
}

/// Wait for a condition to become true within a timeout
///
/// Polls the condition every 50ms until it returns true or timeout expires.
/// Returns Ok(true) if condition was met, Ok(false) if timed out.
///
/// # Example
///
/// ```text
/// // Wait up to 2 seconds for window to appear in client list
/// let appeared = wait_for(Duration::from_secs(2), || {
///     let clients = ewmh.get_client_list()?;
///     Ok(clients.contains(&window_id))
/// })?;
///
/// assert!(appeared, "Window did not appear in client list");
/// ```
pub fn wait_for<F>(timeout: Duration, condition: F) -> Result<bool>
where
    F: FnMut() -> Result<bool>,
{
    wait_for_with_interval(timeout, DEFAULT_POLL_INTERVAL, condition)
}

/// Wait for a condition with custom poll interval
///
/// Use shorter intervals for time-sensitive tests, longer for
/// expensive condition checks.
pub fn wait_for_with_interval<F>(
    timeout: Duration,
    interval: Duration,
    mut condition: F,
) -> Result<bool>
where
    F: FnMut() -> Result<bool>,
{
    let start = Instant::now();
    while start.elapsed() < timeout {
        if condition()? {
            return Ok(true);
        }
        thread::sleep(interval);
    }
    Ok(false)
}

/// Wait for a value to appear, returning it on success
///
/// Similar to wait_for but returns the value when found.
/// Returns None on timeout.
///
/// # Example
///
/// ```text
/// // Wait for active window to change
/// let new_active = wait_for_value(Duration::from_secs(1), || {
///     ewmh.get_active_window()
/// })?;
///
/// match new_active {
///     Some(window) => println!("Active window: {:x}", window),
///     None => println!("Timed out waiting for focus"),
/// }
/// ```
pub fn wait_for_value<F, T>(timeout: Duration, mut getter: F) -> Result<Option<T>>
where
    F: FnMut() -> Result<Option<T>>,
{
    let start = Instant::now();
    while start.elapsed() < timeout {
        if let Some(value) = getter()? {
            return Ok(Some(value));
        }
        thread::sleep(DEFAULT_POLL_INTERVAL);
    }
    Ok(None)
}

/// Wait for a count to reach a target value
///
/// Useful for waiting until N windows exist.
///
/// # Example
///
/// ```text
/// // Wait for 3 windows to appear
/// let reached = wait_for_count(Duration::from_secs(2), 3, || {
///     Ok(ewmh.get_client_list()?.len())
/// })?;
/// ```
pub fn wait_for_count<F>(timeout: Duration, target: usize, mut counter: F) -> Result<bool>
where
    F: FnMut() -> Result<usize>,
{
    wait_for(timeout, || Ok(counter()? >= target))
}

/// Retry an operation until it succeeds or times out
///
/// Unlike wait_for, this retries operations that may fail transiently.
/// Returns the successful result or the last error on timeout.
///
/// # Example
///
/// ```text
/// // Retry getting window geometry (may fail if window not yet created)
/// let geometry = retry_until(Duration::from_secs(1), || {
///     ewmh.get_geometry(window_id)
/// })?;
/// ```
pub fn retry_until<F, T>(timeout: Duration, mut operation: F) -> Result<T>
where
    F: FnMut() -> Result<T>,
{
    let start = Instant::now();
    let mut last_error = None;

    while start.elapsed() < timeout {
        match operation() {
            Ok(value) => return Ok(value),
            Err(e) => {
                last_error = Some(e);
                thread::sleep(DEFAULT_POLL_INTERVAL);
            }
        }
    }

    Err(last_error.unwrap_or_else(|| {
        super::Error::StartupTimeout(timeout.as_millis() as u64)
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_wait_for_immediate_true() {
        let result = wait_for(Duration::from_millis(100), || Ok(true)).unwrap();
        assert!(result);
    }

    #[test]
    fn test_wait_for_timeout() {
        let start = Instant::now();
        let result = wait_for(Duration::from_millis(100), || Ok(false)).unwrap();
        assert!(!result);
        assert!(start.elapsed() >= Duration::from_millis(100));
    }

    #[test]
    fn test_wait_for_count() {
        let mut count = 0;
        let result = wait_for_count(Duration::from_millis(200), 3, || {
            count += 1;
            Ok(count)
        })
        .unwrap();
        assert!(result);
        assert!(count >= 3);
    }

    #[test]
    fn test_wait_for_value() {
        let mut attempts = 0;
        let result = wait_for_value(Duration::from_millis(200), || {
            attempts += 1;
            if attempts >= 3 {
                Ok(Some(42))
            } else {
                Ok(None)
            }
        })
        .unwrap();
        assert_eq!(result, Some(42));
    }
}
