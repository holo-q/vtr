//! X11-specific errors

/// Errors that can occur during X11 operations
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// X server backend not available
    #[error("X server backend not available: {0}")]
    BackendNotAvailable(String),

    /// X server failed to start
    #[error("X server failed to start within {0}ms")]
    StartupTimeout(u64),

    /// Failed to spawn process
    #[error("Failed to spawn process: {0}")]
    SpawnFailed(#[from] std::io::Error),

    /// X11 protocol error
    #[error("X11 protocol error: {0}")]
    X11Error(#[from] x11rb::errors::ConnectionError),

    /// X11 connect error
    #[error("X11 connect error: {0}")]
    X11ConnectError(#[from] x11rb::errors::ConnectError),

    /// X11 reply error
    #[error("X11 reply error: {0}")]
    X11ReplyError(#[from] x11rb::errors::ReplyError),

    /// X11 ID error
    #[error("X11 ID error: {0}")]
    X11IdError(#[from] x11rb::errors::ReplyOrIdError),

    /// XTEST not available
    #[error("XTEST extension not available")]
    XtestNotAvailable,

    /// Invalid keycode
    #[error("Invalid keycode: {0}")]
    InvalidKeycode(u8),

    /// Window manager binary not found
    #[error("Window manager not found: {0}")]
    WmNotFound(String),

    /// Window manager crashed during startup
    #[error("Window manager crashed: {0}")]
    WmCrashed(String),

    /// State comparison failed
    #[error("State comparison failed: {0}")]
    ComparisonFailed(String),
}

pub type Result<T> = std::result::Result<T, Error>;
