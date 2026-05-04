//! Test sandbox and isolation utilities
//!
//! Provides XDG directory isolation and temporary environment management
//! to ensure tests don't interfere with user configuration.

use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use super::Result;

/// Counter for unique sandbox IDs within a process
///
/// Combined with PID, guarantees unique sandbox directories even when
/// multiple tests run in parallel threads (e.g., `cargo test`).
static SANDBOX_COUNTER: AtomicU32 = AtomicU32::new(0);

/// Isolated sandbox for test execution
///
/// Creates temporary XDG directories and manages environment variables
/// to isolate tests from user configuration and other tests.
///
/// # XDG Directories
///
/// The sandbox creates isolated versions of:
/// - `XDG_CONFIG_HOME` - Configuration files
/// - `XDG_DATA_HOME` - Application data
/// - `XDG_CACHE_HOME` - Cached data
/// - `XDG_RUNTIME_DIR` - Runtime files (sockets, etc.)
///
/// # Example
///
/// ```text
/// let sandbox = Sandbox::new("my-test")?;
///
/// // Get environment variables to pass to child process
/// let env_vars = sandbox.env_vars();
///
/// // Create config file in sandbox
/// sandbox.write_config("myapp/config.toml", "key = \"value\"")?;
///
/// // Start process with isolated environment
/// let mut wm = TestProcess::spawn("my-wm", &[])
///     .envs(sandbox.env_vars())
///     .start()?;
///
/// // Sandbox cleaned up on drop
/// ```
pub struct Sandbox {
    /// Base directory for this sandbox
    base_dir: PathBuf,
    /// XDG_CONFIG_HOME
    config_home: PathBuf,
    /// XDG_DATA_HOME
    data_home: PathBuf,
    /// XDG_CACHE_HOME
    cache_home: PathBuf,
    /// XDG_RUNTIME_DIR
    runtime_dir: PathBuf,
    /// Additional environment variables
    extra_env: HashMap<String, String>,
    /// Whether to clean up on drop
    cleanup_on_drop: bool,
}

impl Sandbox {
    /// Create a new sandbox with a unique name
    ///
    /// The sandbox is created under `/tmp/vtr-x11-sandbox-{name}-{pid}-{id}/`.
    /// Each call gets a unique ID via atomic counter, ensuring parallel tests
    /// within the same process don't collide.
    pub fn new(name: &str) -> Result<Self> {
        let pid = std::process::id();
        let id = SANDBOX_COUNTER.fetch_add(1, Ordering::SeqCst);
        let base_dir = PathBuf::from(format!("/tmp/vtr-x11-sandbox-{}-{}-{}", name, pid, id));

        let config_home = base_dir.join("config");
        let data_home = base_dir.join("data");
        let cache_home = base_dir.join("cache");
        let runtime_dir = base_dir.join("run");

        // Create directories
        fs::create_dir_all(&config_home)?;
        fs::create_dir_all(&data_home)?;
        fs::create_dir_all(&cache_home)?;
        fs::create_dir_all(&runtime_dir)?;

        // Set runtime dir permissions (required by spec)
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&runtime_dir, fs::Permissions::from_mode(0o700))?;
        }

        Ok(Self {
            base_dir,
            config_home,
            data_home,
            cache_home,
            runtime_dir,
            extra_env: HashMap::new(),
            cleanup_on_drop: true,
        })
    }

    /// Create sandbox in a specific directory
    pub fn in_dir(dir: impl AsRef<Path>) -> Result<Self> {
        let base_dir = dir.as_ref().to_path_buf();

        let config_home = base_dir.join("config");
        let data_home = base_dir.join("data");
        let cache_home = base_dir.join("cache");
        let runtime_dir = base_dir.join("run");

        fs::create_dir_all(&config_home)?;
        fs::create_dir_all(&data_home)?;
        fs::create_dir_all(&cache_home)?;
        fs::create_dir_all(&runtime_dir)?;

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&runtime_dir, fs::Permissions::from_mode(0o700))?;
        }

        Ok(Self {
            base_dir,
            config_home,
            data_home,
            cache_home,
            runtime_dir,
            extra_env: HashMap::new(),
            cleanup_on_drop: true,
        })
    }

    /// Don't clean up sandbox on drop
    ///
    /// Useful for debugging - inspect sandbox contents after test.
    pub fn keep(mut self) -> Self {
        self.cleanup_on_drop = false;
        self
    }

    /// Add an extra environment variable
    pub fn env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.extra_env.insert(key.into(), value.into());
        self
    }

    /// Disable D-Bus for this sandbox
    ///
    /// Sets `DBUS_SESSION_BUS_ADDRESS=""` to prevent D-Bus connections.
    /// Useful for testing core WM functionality without D-Bus.
    pub fn no_dbus(self) -> Self {
        self.env("DBUS_SESSION_BUS_ADDRESS", "")
    }

    /// Get XDG_CONFIG_HOME path
    pub fn config_home(&self) -> &Path {
        &self.config_home
    }

    /// Get XDG_DATA_HOME path
    pub fn data_home(&self) -> &Path {
        &self.data_home
    }

    /// Get XDG_CACHE_HOME path
    pub fn cache_home(&self) -> &Path {
        &self.cache_home
    }

    /// Get XDG_RUNTIME_DIR path
    pub fn runtime_dir(&self) -> &Path {
        &self.runtime_dir
    }

    /// Get base sandbox directory
    pub fn base_dir(&self) -> &Path {
        &self.base_dir
    }

    /// Get all environment variables for child processes
    pub fn env_vars(&self) -> HashMap<String, String> {
        let mut vars = HashMap::new();

        vars.insert(
            "XDG_CONFIG_HOME".to_string(),
            self.config_home.to_string_lossy().into_owned(),
        );
        vars.insert(
            "XDG_DATA_HOME".to_string(),
            self.data_home.to_string_lossy().into_owned(),
        );
        vars.insert(
            "XDG_CACHE_HOME".to_string(),
            self.cache_home.to_string_lossy().into_owned(),
        );
        vars.insert(
            "XDG_RUNTIME_DIR".to_string(),
            self.runtime_dir.to_string_lossy().into_owned(),
        );

        // Add extra env vars
        for (k, v) in &self.extra_env {
            vars.insert(k.clone(), v.clone());
        }

        vars
    }

    /// Write a configuration file to XDG_CONFIG_HOME
    ///
    /// Creates parent directories as needed.
    pub fn write_config(&self, relative_path: &str, content: &str) -> Result<PathBuf> {
        let path = self.config_home.join(relative_path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&path, content)?;
        Ok(path)
    }

    /// Write a data file to XDG_DATA_HOME
    pub fn write_data(&self, relative_path: &str, content: &str) -> Result<PathBuf> {
        let path = self.data_home.join(relative_path);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&path, content)?;
        Ok(path)
    }

    /// Read a file from the sandbox
    pub fn read_file(&self, relative_path: &str) -> Result<String> {
        let path = self.base_dir.join(relative_path);
        Ok(fs::read_to_string(path)?)
    }

    /// Check if a file exists in the sandbox
    pub fn file_exists(&self, relative_path: &str) -> bool {
        self.base_dir.join(relative_path).exists()
    }

    /// List files in a sandbox subdirectory
    pub fn list_files(&self, relative_path: &str) -> Result<Vec<String>> {
        let path = self.base_dir.join(relative_path);
        if !path.exists() {
            return Ok(vec![]);
        }

        let mut files = vec![];
        for entry in fs::read_dir(path)? {
            let entry = entry?;
            if let Some(name) = entry.file_name().to_str() {
                files.push(name.to_string());
            }
        }
        Ok(files)
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        if self.cleanup_on_drop {
            let _ = fs::remove_dir_all(&self.base_dir);
        }
    }
}

/// Apply sandbox environment to current process
///
/// Sets XDG environment variables in the current process.
/// Useful for tests that run in-process rather than spawning children.
///
/// Returns the previous values so they can be restored.
pub fn apply_env(sandbox: &Sandbox) -> HashMap<String, Option<String>> {
    let vars = sandbox.env_vars();
    let mut previous = HashMap::new();

    for (key, value) in &vars {
        previous.insert(key.clone(), env::var(key).ok());
        env::set_var(key, value);
    }

    previous
}

/// Restore environment variables from a previous state
pub fn restore_env(previous: HashMap<String, Option<String>>) {
    for (key, value) in previous {
        match value {
            Some(v) => env::set_var(&key, &v),
            None => env::remove_var(&key),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sandbox_creation() {
        let sandbox = Sandbox::new("test").unwrap();

        assert!(sandbox.config_home().exists());
        assert!(sandbox.data_home().exists());
        assert!(sandbox.cache_home().exists());
        assert!(sandbox.runtime_dir().exists());

        // Should clean up on drop
        let base = sandbox.base_dir().to_path_buf();
        drop(sandbox);
        assert!(!base.exists());
    }

    #[test]
    fn test_sandbox_keep() {
        let sandbox = Sandbox::new("test-keep").unwrap().keep();
        let base = sandbox.base_dir().to_path_buf();
        drop(sandbox);

        // Should NOT clean up
        assert!(base.exists());

        // Manual cleanup
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn test_sandbox_config_write() {
        let sandbox = Sandbox::new("test-config").unwrap();

        let path = sandbox
            .write_config("myapp/config.toml", "key = \"value\"")
            .unwrap();
        assert!(path.exists());

        let content = fs::read_to_string(&path).unwrap();
        assert_eq!(content, "key = \"value\"");
    }

    #[test]
    fn test_sandbox_env_vars() {
        let sandbox = Sandbox::new("test-env")
            .unwrap()
            .no_dbus()
            .env("CUSTOM_VAR", "custom_value");

        let vars = sandbox.env_vars();

        assert!(vars.contains_key("XDG_CONFIG_HOME"));
        assert!(vars.contains_key("XDG_DATA_HOME"));
        assert!(vars.contains_key("XDG_CACHE_HOME"));
        assert!(vars.contains_key("XDG_RUNTIME_DIR"));
        assert_eq!(vars.get("DBUS_SESSION_BUS_ADDRESS"), Some(&"".to_string()));
        assert_eq!(vars.get("CUSTOM_VAR"), Some(&"custom_value".to_string()));
    }
}
