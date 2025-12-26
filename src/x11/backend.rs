//! X server backend abstraction (Xvfb/Xephyr)
//!
//! Provides unified interface for starting either headless (Xvfb) or
//! visual (Xephyr) X servers for testing.

use std::process::{Command, Stdio};

/// X server backend for testing
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    /// Xvfb - headless X server (no visible window)
    ///
    /// Preferred for:
    /// - CI/automated testing
    /// - Fast iteration
    /// - No display required
    Xvfb,

    /// Xephyr - nested X server (shows a window)
    ///
    /// Preferred for:
    /// - Visual debugging
    /// - Watching synthetic input
    /// - Interactive development
    Xephyr,
}

impl Backend {
    /// Determine backend from environment
    ///
    /// Priority:
    /// 1. `X11_TEST_VISUAL=1` → Xephyr (for debugging)
    /// 2. Xvfb available → Xvfb (headless default)
    /// 3. Xephyr available → Xephyr (fallback)
    /// 4. None available → error at build time
    pub fn from_env() -> Self {
        if std::env::var("X11_TEST_VISUAL")
            .map(|v| v == "1")
            .unwrap_or(false)
        {
            Self::Xephyr
        } else if Self::is_available(Self::Xvfb) {
            Self::Xvfb
        } else {
            Self::Xephyr
        }
    }

    /// Check if this backend binary is available in PATH
    pub fn is_available(self) -> bool {
        Command::new("which")
            .arg(self.binary_name())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map(|s| s.success())
            .unwrap_or(false)
    }

    /// Get the binary name for this backend
    pub fn binary_name(self) -> &'static str {
        match self {
            Self::Xvfb => "Xvfb",
            Self::Xephyr => "Xephyr",
        }
    }

    /// Build command arguments for this backend
    ///
    /// Returns the Command ready to spawn (without display arg - caller adds that)
    pub(crate) fn build_command(
        self,
        display_num: u32,
        width: u32,
        height: u32,
    ) -> Command {
        let display_str = format!(":{}", display_num);

        match self {
            Self::Xvfb => {
                let mut cmd = Command::new("Xvfb");
                cmd.arg(&display_str)
                    .arg("-screen")
                    .arg("0")
                    .arg(format!("{}x{}x24", width, height))
                    .arg("-ac") // Disable access control
                    .arg("-nolisten")
                    .arg("tcp")
                    .stdout(Stdio::null())
                    .stderr(Stdio::null());
                cmd
            }
            Self::Xephyr => {
                let mut cmd = Command::new("Xephyr");
                cmd.arg(&display_str)
                    .arg("-br") // Black root window
                    .arg("-ac") // Disable access control
                    .arg("-screen")
                    .arg(format!("{}x{}", width, height))
                    .arg("-resizeable")
                    .arg("-title")
                    .arg(format!("vtr-x11-{}", display_num))
                    .stdout(Stdio::null())
                    .stderr(Stdio::null());
                cmd
            }
        }
    }
}

impl Default for Backend {
    fn default() -> Self {
        Self::from_env()
    }
}

impl std::fmt::Display for Backend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Xvfb => write!(f, "Xvfb (headless)"),
            Self::Xephyr => write!(f, "Xephyr (visual)"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_backend_binary_names() {
        assert_eq!(Backend::Xvfb.binary_name(), "Xvfb");
        assert_eq!(Backend::Xephyr.binary_name(), "Xephyr");
    }

    #[test]
    fn test_backend_display() {
        assert_eq!(format!("{}", Backend::Xvfb), "Xvfb (headless)");
        assert_eq!(format!("{}", Backend::Xephyr), "Xephyr (visual)");
    }
}
