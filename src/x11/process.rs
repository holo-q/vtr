//! Process lifecycle management for test applications
//!
//! Helpers for spawning, monitoring, and cleaning up test processes
//! (window managers, desktop environments, etc.)

use std::collections::HashMap;
use std::ffi::OsStr;
use std::io::{BufRead, BufReader};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use super::Result;

/// Default startup delay for WM/application initialization
const DEFAULT_STARTUP_DELAY: Duration = Duration::from_millis(500);

/// Process state after startup verification
#[derive(Debug)]
pub enum ProcessState {
    /// Process is running
    Running,
    /// Process exited with status
    Exited(ExitStatus),
    /// Process exited with captured stderr
    ExitedWithError {
        status: ExitStatus,
        stderr: String,
    },
}

/// Managed test process
///
/// Wraps a child process with lifecycle management and cleanup.
/// The process is killed when this struct is dropped.
///
/// # Example
///
/// ```text
/// let mut wm = TestProcess::spawn("howm", &["--replace", "--debug"])
///     .env("DISPLAY", session.display())
///     .startup_delay(Duration::from_secs(1))
///     .start()?;
///
/// // Verify it started successfully
/// match wm.verify_started()? {
///     ProcessState::Running => println!("WM started"),
///     ProcessState::ExitedWithError { stderr, .. } => {
///         panic!("WM crashed: {}", stderr);
///     }
///     _ => {}
/// }
///
/// // ... run tests ...
///
/// // Process killed on drop
/// ```
pub struct TestProcess {
    child: Child,
    #[allow(dead_code)] // Used for debugging/logging
    name: String,
}

impl TestProcess {
    /// Create a new process builder
    pub fn spawn<S: AsRef<OsStr>>(program: S, args: &[&str]) -> TestProcessBuilder {
        TestProcessBuilder::new(program, args)
    }

    /// Check if process is still running
    pub fn is_running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// Get process ID
    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    /// Verify the process started successfully
    ///
    /// Waits a short time then checks if process is still running.
    /// If it exited, captures stderr for error reporting.
    pub fn verify_started(&mut self) -> Result<ProcessState> {
        match self.child.try_wait()? {
            None => Ok(ProcessState::Running),
            Some(status) => {
                // Process already exited - try to get stderr
                if let Some(ref mut stderr) = self.child.stderr {
                    let reader = BufReader::new(stderr);
                    let lines: Vec<String> = reader.lines().filter_map(|l| l.ok()).collect();
                    if !lines.is_empty() {
                        return Ok(ProcessState::ExitedWithError {
                            status,
                            stderr: lines.join("\n"),
                        });
                    }
                }
                Ok(ProcessState::Exited(status))
            }
        }
    }

    /// Wait for the process to exit
    pub fn wait(&mut self) -> Result<ExitStatus> {
        Ok(self.child.wait()?)
    }

    /// Kill the process
    pub fn kill(&mut self) -> Result<()> {
        let _ = self.child.kill();
        let _ = self.child.wait();
        Ok(())
    }

    /// Send a signal to the process (Unix only)
    #[cfg(unix)]
    pub fn signal(&self, signal: i32) -> Result<()> {
        unsafe {
            libc::kill(self.child.id() as i32, signal);
        }
        Ok(())
    }
}

impl Drop for TestProcess {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Builder for test processes
pub struct TestProcessBuilder {
    program: String,
    args: Vec<String>,
    env: HashMap<String, String>,
    startup_delay: Duration,
    capture_stderr: bool,
    working_dir: Option<String>,
}

impl TestProcessBuilder {
    fn new<S: AsRef<OsStr>>(program: S, args: &[&str]) -> Self {
        Self {
            program: program.as_ref().to_string_lossy().into_owned(),
            args: args.iter().map(|s| s.to_string()).collect(),
            env: HashMap::new(),
            startup_delay: DEFAULT_STARTUP_DELAY,
            capture_stderr: true,
            working_dir: None,
        }
    }

    /// Set an environment variable
    pub fn env(mut self, key: impl Into<String>, value: impl Into<String>) -> Self {
        self.env.insert(key.into(), value.into());
        self
    }

    /// Set multiple environment variables
    pub fn envs<I, K, V>(mut self, vars: I) -> Self
    where
        I: IntoIterator<Item = (K, V)>,
        K: Into<String>,
        V: Into<String>,
    {
        for (k, v) in vars {
            self.env.insert(k.into(), v.into());
        }
        self
    }

    /// Set startup delay before verification
    pub fn startup_delay(mut self, delay: Duration) -> Self {
        self.startup_delay = delay;
        self
    }

    /// Set working directory
    pub fn working_dir(mut self, dir: impl Into<String>) -> Self {
        self.working_dir = Some(dir.into());
        self
    }

    /// Don't capture stderr
    pub fn no_capture(mut self) -> Self {
        self.capture_stderr = false;
        self
    }

    /// Start the process
    pub fn start(self) -> Result<TestProcess> {
        let mut cmd = Command::new(&self.program);
        cmd.args(&self.args);

        for (k, v) in &self.env {
            cmd.env(k, v);
        }

        if let Some(ref dir) = self.working_dir {
            cmd.current_dir(dir);
        }

        // Capture stderr for error reporting
        if self.capture_stderr {
            cmd.stderr(Stdio::piped());
        }

        // Don't inherit stdin
        cmd.stdin(Stdio::null());

        let child = cmd.spawn()?;

        // Wait for startup
        thread::sleep(self.startup_delay);

        Ok(TestProcess {
            child,
            name: self.program,
        })
    }
}

/// Find a binary in common locations
///
/// Searches for the binary in:
/// 1. target/release/{name}
/// 2. target/debug/{name}
/// 3. PATH
///
/// Returns the first found path.
pub fn find_binary(name: &str) -> Option<String> {
    // Check relative paths (for running from project directory)
    let candidates = [
        format!("target/release/{}", name),
        format!("target/debug/{}", name),
        format!("../target/release/{}", name),
        format!("../target/debug/{}", name),
    ];

    for path in &candidates {
        if std::path::Path::new(path).exists() {
            return Some(path.clone());
        }
    }

    // Check PATH
    if let Ok(output) = Command::new("which").arg(name).output() {
        if output.status.success() {
            if let Ok(path) = String::from_utf8(output.stdout) {
                return Some(path.trim().to_string());
            }
        }
    }

    // Check well-known locations for spaceship projects
    if let Ok(home) = std::env::var("HOME") {
        let spaceship_paths = [
            format!("{}/Workspace/Lib/{}/target/release/{}", home, name, name),
            format!("{}/Workspace/Lib/{}/target/debug/{}", home, name, name),
        ];
        for path in &spaceship_paths {
            if std::path::Path::new(path).exists() {
                return Some(path.clone());
            }
        }
    }

    None
}

/// Wait for a process to exit within timeout
///
/// Returns the exit status if process exited, None if timed out.
pub fn wait_for_exit(process: &mut TestProcess, timeout: Duration) -> Result<Option<ExitStatus>> {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if let Some(status) = process.child.try_wait()? {
            return Ok(Some(status));
        }
        thread::sleep(Duration::from_millis(50));
    }
    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_find_binary_in_path() {
        // 'true' should exist in PATH on any Unix system
        let result = find_binary("true");
        assert!(result.is_some());
    }

    #[test]
    fn test_process_lifecycle() {
        let mut process = TestProcess::spawn("sleep", &["0.1"])
            .startup_delay(Duration::from_millis(50))
            .start()
            .unwrap();

        assert!(process.is_running());

        // Wait for it to finish
        thread::sleep(Duration::from_millis(150));
        assert!(!process.is_running());
    }
}
