//! Generic logging infrastructure with SIGHUP hot-reload
//!
//! VTR provides generic logging infrastructure that takes configuration as arguments,
//! allowing different consumers (like spaceship-std) to provide their own paths.
//!
//! # Output Sinks
//!
//! - **journald**: Always enabled - view with `journalctl -t {component}`
//! - **stderr**: Enabled when running interactively (TTY detected) or with --debug
//!
//! This dual output ensures daemons log properly via systemd while interactive
//! debugging shows output directly in the terminal.
//!
//! # Config Format
//!
//! The config file (TOML) should have this structure:
//!
//! ```toml
//! [levels]
//! # global = "debug"  # Uncomment to override ALL components
//! default = "info"
//! mycomponent = "debug"
//! ```
//!
//! # Precedence
//!
//! 1. `--debug` flag (if passed) - forces debug level
//! 2. `global` in config (if set) - overrides everything
//! 3. Component-specific level
//! 4. `default` level
//! 5. Hardcoded "info"
//!
//! # Usage
//!
//! For generic usage, create a `LoggingConfig` and call init functions directly:
//!
//! ```rust,ignore
//! use vtr::logging::{LoggingConfig, LoggingArgs, init};
//!
//! let config = LoggingConfig {
//!     component: "myapp",
//!     config_path: PathBuf::from("/path/to/logging.toml"),
//!     level_cache_path: Some(PathBuf::from("/run/user/1000/myapp.level")),
//! };
//!
//! init(config, "myapp_crate", &args);
//! ```
//!
//! For spaceship applications, use spaceship-std which provides wrappers
//! with spaceship-specific paths.

use clap::Args;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use tracing_subscriber::fmt;
use tracing_subscriber::prelude::*;
use tracing_subscriber::{reload, EnvFilter};

use crate::trace::{
    BufferedLayer, CompactingJournaldLayer, JournaldLayer, LogBuffer, TuiLoggingGuard, VtrFormat,
};

// ═══════════════════════════════════════════════════════════════════════════════
// CLI Args - flatten into your clap Parser to get --debug for free
// ═══════════════════════════════════════════════════════════════════════════════

/// Logging arguments for CLI tools - flatten this into your clap Parser.
///
/// Provides the standard `--debug` flag that all VTR tools must support.
/// The flag is global so it works with any subcommand.
///
/// **VTR-driven development**: Location (module:function:file:line) is ALWAYS shown
/// in stderr output. The `--debug` flag now only controls:
/// - Force debug log level (override config)
/// - Force stderr output even when not TTY (useful for CI/scripts)
///
/// # Example
/// ```rust,ignore
/// #[derive(Parser)]
/// struct Cli {
///     #[command(flatten)]
///     logging: vtr::logging::LoggingArgs,
///
///     #[command(subcommand)]
///     command: Commands,
/// }
/// ```
#[derive(Args, Debug, Clone, Default)]
pub struct LoggingArgs {
    /// Enable debug logging (forces debug level + stderr output)
    #[arg(long, global = true)]
    pub debug: bool,
}

// ═══════════════════════════════════════════════════════════════════════════════
// Configuration
// ═══════════════════════════════════════════════════════════════════════════════

/// Configuration for logging initialization.
///
/// Unlike spaceship-std which hardcodes paths, VTR's logging takes paths as
/// arguments. This allows different consumers to provide their own conventions.
///
/// # Example
///
/// ```rust,ignore
/// let config = LoggingConfig {
///     component: "myapp",
///     config_path: PathBuf::from("/path/to/logging.toml"),
///     level_cache_path: Some(PathBuf::from("/run/user/1000/myapp.level")),
/// };
/// ```
#[derive(Debug, Clone)]
pub struct LoggingConfig {
    /// Component name for config lookup and journald identifier.
    /// This appears in `journalctl -t {component}`.
    pub component: &'static str,

    /// Path to the logging.toml config file.
    /// The file should have `[levels]` section with component-specific levels.
    pub config_path: PathBuf,

    /// Optional path to cache the active log level.
    /// If set, the current level is written here at startup and on SIGHUP reload.
    /// Useful for tools that want to display the current level without parsing config.
    pub level_cache_path: Option<PathBuf>,
}

// ═══════════════════════════════════════════════════════════════════════════════
// Level Loading
// ═══════════════════════════════════════════════════════════════════════════════

/// Load log level from a TOML config file.
///
/// # Arguments
/// * `config_path` - Path to the logging.toml file
/// * `component` - The component name to look up in config (e.g., "babel")
/// * `filter_target` - The actual module path to filter (e.g., "claude_babel")
///
/// # Precedence
/// 1. `global` override in config (if set) - applies to ALL crates
/// 2. Component-specific level
/// 3. `default` level
/// 4. Hardcoded "info"
///
/// # Returns
/// A filter string suitable for `EnvFilter::new()`. Either:
/// - Just the level (e.g., "debug") for global override
/// - Target=level (e.g., "claude_babel=debug") for component-specific
pub fn load_level(config_path: &Path, component: &str, filter_target: &str) -> String {
    if let Ok(content) = std::fs::read_to_string(config_path) {
        if let Ok(config) = toml::from_str::<toml::Value>(&content) {
            if let Some(levels) = config.get("levels") {
                // Global override takes precedence over everything
                // Returns just the level (e.g., "trace") to enable for ALL crates
                if let Some(global) = levels.get("global").and_then(|v| v.as_str()) {
                    return global.to_string();
                }
                // Try component-specific level
                if let Some(level) = levels.get(component).and_then(|v| v.as_str()) {
                    return format!("{}={}", filter_target, level);
                }
                // Fall back to default level
                if let Some(default) = levels.get("default").and_then(|v| v.as_str()) {
                    return format!("{}={}", filter_target, default);
                }
            }
        }
    }
    // Hardcoded fallback
    format!("{}=info", filter_target)
}

/// Cache the active log level to a file.
///
/// Writes to the specified path. The file contains just the effective level
/// (e.g., "debug", "info"). This is fire-and-forget - failures are silently ignored.
///
/// # Arguments
/// * `path` - Where to write the level file
/// * `filter_str` - The filter string (e.g., "babel=debug" or "debug")
pub fn cache_loglevel(path: &Path, filter_str: &str) {
    // Extract just the level from filter_str (e.g., "babel=debug" → "debug", or "debug" → "debug")
    let level = if let Some(eq_pos) = filter_str.find('=') {
        &filter_str[eq_pos + 1..]
    } else {
        filter_str
    };

    // Ensure parent directory exists
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    // Write level (fire-and-forget)
    let _ = std::fs::write(path, level);
}

// ═══════════════════════════════════════════════════════════════════════════════
// Initialization Functions
// ═══════════════════════════════════════════════════════════════════════════════

/// Initialize logging with standard journald + optional stderr output.
///
/// # Arguments
/// * `config` - Logging configuration (paths, component name)
/// * `crate_name` - The crate name for filtering (usually `module_path!()`)
/// * `args` - CLI args with --debug flag
///
/// # Output Sinks
/// - **journald**: Always enabled
/// - **stderr**: Enabled when TTY detected or --debug passed
///
/// # SIGHUP Reload
/// Unless --debug is passed, spawns a thread that listens for SIGHUP and reloads
/// the log level from config.
pub fn init(config: LoggingConfig, crate_name: &'static str, args: &LoggingArgs) {
    let debug = args.debug;
    let filter_str = if debug {
        "debug".to_string()
    } else {
        load_level(&config.config_path, config.component, crate_name)
    };

    // Cache the active log level if path is configured
    if let Some(ref cache_path) = config.level_cache_path {
        cache_loglevel(cache_path, &filter_str);
    }

    let filter = EnvFilter::new(&filter_str);
    let (filter_layer, reload_handle) = reload::Layer::new(filter);

    let journald = JournaldLayer::new()
        .expect("Failed to connect to journald")
        .with_syslog_identifier(config.component.to_string());

    // Add stderr output when running interactively OR when --debug is passed
    let is_tty = std::io::stderr().is_terminal();
    let use_stderr = is_tty || debug;

    if use_stderr {
        // Interactive mode: journald + stderr with VTR format
        let vtr_format = VtrFormat::new();

        let stderr_layer = fmt::layer()
            .with_writer(std::io::stderr)
            .with_ansi(true)
            .event_format(vtr_format);

        tracing_subscriber::registry()
            .with(filter_layer)
            .with(journald)
            .with(stderr_layer)
            .init();
    } else {
        // Daemon mode: journald only
        tracing_subscriber::registry()
            .with(filter_layer)
            .with(journald)
            .init();
    }

    // Spawn SIGHUP handler for hot-reload (skip in debug mode - fixed level)
    if !debug {
        let component = config.component;
        let config_path = config.config_path.clone();
        let cache_path = config.level_cache_path.clone();

        std::thread::spawn(move || {
            use signal_hook::iterator::Signals;
            let mut signals = Signals::new([signal_hook::consts::SIGHUP]).unwrap();
            for _ in signals.forever() {
                let new_filter_str = load_level(&config_path, component, crate_name);
                let new_filter = EnvFilter::new(&new_filter_str);
                if reload_handle.reload(new_filter).is_ok() {
                    // Update cached level
                    if let Some(ref path) = cache_path {
                        cache_loglevel(path, &new_filter_str);
                    }
                    tracing::info!("Logging config reloaded");
                } else {
                    break; // Subscriber dropped, exit thread
                }
            }
        });
    }
}

/// Initialize logging with compacting journald layer.
///
/// Same as `init()` but uses `CompactingJournaldLayer` which consolidates
/// consecutive duplicate log entries (same file:line:vtr_kind) with a ×N suffix.
///
/// Ideal for daemons with polling loops that emit repetitive logs.
///
/// # Arguments
/// * `config` - Logging configuration (paths, component name)
/// * `crate_name` - The crate name for filtering (usually `module_path!()`)
/// * `args` - CLI args with --debug flag
pub fn init_compacting(config: LoggingConfig, crate_name: &'static str, args: &LoggingArgs) {
    let debug = args.debug;
    let filter_str = if debug {
        "debug".to_string()
    } else {
        load_level(&config.config_path, config.component, crate_name)
    };

    if let Some(ref cache_path) = config.level_cache_path {
        cache_loglevel(cache_path, &filter_str);
    }

    let filter = EnvFilter::new(&filter_str);
    let (filter_layer, reload_handle) = reload::Layer::new(filter);

    // Use compacting layer instead of regular JournaldLayer
    let journald = CompactingJournaldLayer::new()
        .expect("Failed to connect to journald")
        .with_syslog_identifier(config.component.to_string());

    let is_tty = std::io::stderr().is_terminal();
    let use_stderr = is_tty || debug;

    if use_stderr {
        let vtr_format = VtrFormat::new();

        let stderr_layer = fmt::layer()
            .with_writer(std::io::stderr)
            .with_ansi(true)
            .event_format(vtr_format);

        tracing_subscriber::registry()
            .with(filter_layer)
            .with(journald)
            .with(stderr_layer)
            .init();
    } else {
        tracing_subscriber::registry()
            .with(filter_layer)
            .with(journald)
            .init();
    }

    if !debug {
        let component = config.component;
        let config_path = config.config_path.clone();
        let cache_path = config.level_cache_path.clone();

        std::thread::spawn(move || {
            use signal_hook::iterator::Signals;
            let mut signals = Signals::new([signal_hook::consts::SIGHUP]).unwrap();
            for _ in signals.forever() {
                let new_filter_str = load_level(&config_path, component, crate_name);
                let new_filter = EnvFilter::new(&new_filter_str);
                if reload_handle.reload(new_filter).is_ok() {
                    if let Some(ref path) = cache_path {
                        cache_loglevel(path, &new_filter_str);
                    }
                    tracing::info!("Logging config reloaded");
                } else {
                    break;
                }
            }
        });
    }
}

/// Initialize TUI logging with buffered output.
///
/// Returns a guard that flushes buffered logs to stderr when dropped.
/// Logs are buffered during TUI operation, then flushed when TUI exits.
///
/// # Arguments
/// * `config` - Logging configuration (paths, component name)
/// * `crate_name` - The crate name for filtering (usually `module_path!()`)
/// * `args` - CLI args with --debug flag
///
/// # Returns
/// A `TuiLoggingGuard` that flushes logs on drop.
pub fn init_tui(
    config: LoggingConfig,
    crate_name: &'static str,
    args: &LoggingArgs,
) -> TuiLoggingGuard {
    let filter_str = if args.debug {
        format!("{}=debug", crate_name)
    } else {
        load_level(&config.config_path, config.component, crate_name)
    };

    let filter = EnvFilter::new(filter_str);
    let buffer = LogBuffer::new();
    let buffered_layer = BufferedLayer::new(buffer.clone());

    let journald = JournaldLayer::new()
        .expect("Failed to connect to journald")
        .with_syslog_identifier(config.component.to_string());

    tracing_subscriber::registry()
        .with(filter)
        .with(buffered_layer)
        .with(journald)
        .init();

    TuiLoggingGuard::new(buffer)
}

// ═══════════════════════════════════════════════════════════════════════════════
// Macros for module_path!() handling
// ═══════════════════════════════════════════════════════════════════════════════

/// Initialize logging with automatic module path detection.
///
/// This macro uses `module_path!()` to automatically detect the correct
/// filter target, avoiding the binary name vs package name footgun.
///
/// # Arguments
/// * `config` - `LoggingConfig` struct
/// * `args` - `&LoggingArgs` reference
///
/// # Example
///
/// ```rust,ignore
/// use vtr::logging::{LoggingConfig, LoggingArgs};
///
/// let config = LoggingConfig {
///     component: "myapp",
///     config_path: PathBuf::from("/path/to/logging.toml"),
///     level_cache_path: None,
/// };
///
/// vtr::init_logging!(config, &args);
/// ```
#[macro_export]
macro_rules! init_logging {
    ($config:expr, $args:expr) => {
        $crate::logging::init($config, module_path!(), $args)
    };
}

/// Initialize compacting logging with automatic module path detection.
///
/// Same as `init_logging!` but uses `CompactingJournaldLayer`.
#[macro_export]
macro_rules! init_logging_compacting {
    ($config:expr, $args:expr) => {
        $crate::logging::init_compacting($config, module_path!(), $args)
    };
}

/// Initialize TUI logging with automatic module path detection.
///
/// Returns a guard that flushes buffered logs on drop.
#[macro_export]
macro_rules! init_logging_tui {
    ($config:expr, $args:expr) => {
        $crate::logging::init_tui($config, module_path!(), $args)
    };
}
