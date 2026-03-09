//! VTR semantic trace macros
//!
//! These macros emit trace events with semantic meaning:
//! - state!: State machine transitions (◆)
//! - decision!: Branch points taken (?)
//! - boundary!: Module/system boundary crossings (┃)
//! - effect!: Side effects - I/O, mutation (!)
//! - checkpoint!: Milestones reached (●)
//! - scope!: Named regions grouping related events
//!
//! # Example
//!
//! ```rust
//! use vtr::{state, decision, boundary, effect, checkpoint};
//!
//! state!("connection", "Disconnected" => "Connecting");
//! decision!("retry", condition = "timeout", chose = "wait");
//! boundary!("x11", "open_display");
//! effect!("io", "write", path = "/tmp/x");
//! checkpoint!("initialization complete");
//! ```

/// Emit a state transition trace event (◆)
///
/// # Examples
///
/// ```rust,ignore
/// use vtr::state;
/// state!("connection", "Disconnected" => "Connecting");
/// state!("auth", "Pending" => "Verified", user = "alice");
/// ```
#[macro_export]
macro_rules! state {
    ($machine:expr, $from:expr => $to:expr) => {
        tracing::debug!(
            target: "vtr::state",
            vtr_kind = "state",
            machine = $machine,
            from = $from,
            to = $to,
            "◆ {} → {}", $from, $to
        )
    };
    ($machine:expr, $from:expr => $to:expr, $($key:ident = $value:expr),+ $(,)?) => {
        tracing::debug!(
            target: "vtr::state",
            vtr_kind = "state",
            machine = $machine,
            from = $from,
            to = $to,
            $($key = $value,)+
            "◆ {} → {}", $from, $to
        )
    };
}

/// Emit a decision/branch trace event (?)
///
/// Uses debug level since these are often auto-injected by #[vtr::branches].
/// Set RUST_LOG=debug to see branch decisions.
///
/// # Examples
///
/// ```rust,ignore
/// use vtr::decision;
/// decision!("retry", condition = "timeout", chose = "wait");
/// decision!("auth_method", condition = "has_token", chose = "token_auth");
/// ```
#[macro_export]
macro_rules! decision {
    ($name:expr, condition = $cond:expr, chose = $choice:expr) => {
        tracing::debug!(
            target: "vtr::decision",
            vtr_kind = "decision",
            name = $name,
            condition = $cond,
            chose = $choice,
            "? {} → {}", $cond, $choice
        )
    };
    ($name:expr, condition = $cond:expr, chose = $choice:expr, $($key:ident = $value:expr),+ $(,)?) => {
        tracing::debug!(
            target: "vtr::decision",
            vtr_kind = "decision",
            name = $name,
            condition = $cond,
            chose = $choice,
            $($key = $value,)+
            "? {} → {}", $cond, $choice
        )
    };
}

/// Emit a boundary crossing trace event (┃)
///
/// # Examples
///
/// ```rust,ignore
/// use vtr::boundary;
/// boundary!("x11", "open_display");
/// boundary!("dbus", "call", method = "Activate");
/// ```
#[macro_export]
macro_rules! boundary {
    ($system:expr, $operation:expr) => {
        tracing::debug!(
            target: "vtr::boundary",
            vtr_kind = "boundary",
            system = $system,
            operation = $operation,
            "┃ {}::{}", $system, $operation
        )
    };
    ($system:expr, $operation:expr, $($key:ident = $value:expr),+ $(,)?) => {
        tracing::debug!(
            target: "vtr::boundary",
            vtr_kind = "boundary",
            system = $system,
            operation = $operation,
            $($key = $value,)+
            "┃ {}::{}", $system, $operation
        )
    };
}

/// Emit a side effect trace event (!)
///
/// # Examples
///
/// ```rust,ignore
/// use vtr::effect;
/// effect!("io", "write", path = "/tmp/x");
/// effect!("db", "insert", table = "users", id = 42);
/// ```
#[macro_export]
macro_rules! effect {
    ($kind:expr, $operation:expr) => {
        tracing::debug!(
            target: "vtr::effect",
            vtr_kind = "effect",
            effect_type = $kind,
            operation = $operation,
            "! {}::{}", $kind, $operation
        )
    };
    ($kind:expr, $operation:expr, $($key:ident = $value:expr),+ $(,)?) => {
        tracing::debug!(
            target: "vtr::effect",
            vtr_kind = "effect",
            effect_type = $kind,
            operation = $operation,
            $($key = $value,)+
            "! {}::{}", $kind, $operation
        )
    };
}

/// Emit a checkpoint/milestone trace event (●)
///
/// # Examples
///
/// ```rust,ignore
/// use vtr::checkpoint;
/// checkpoint!("initialization complete");
/// checkpoint!("phase_1_done", items_processed = 100);
/// ```
#[macro_export]
macro_rules! checkpoint {
    ($name:expr) => {
        tracing::debug!(
            target: "vtr::checkpoint",
            vtr_kind = "checkpoint",
            name = $name,
            "● {}", $name
        )
    };
    ($name:expr, $($key:ident = $value:expr),+ $(,)?) => {
        tracing::debug!(
            target: "vtr::checkpoint",
            vtr_kind = "checkpoint",
            name = $name,
            $($key = $value,)+
            "● {}", $name
        )
    };
}

/// Emit a trace error event (✗)
///
/// # Examples
///
/// ```rust,ignore
/// use vtr::trace_error;
/// trace_error!("connection failed", reason = "timeout");
/// trace_error!("auth denied", user = "bob", attempts = 3);
/// trace_error!("io failed", error = %e);  // Display format
/// trace_error!("parse failed", error = ?e);  // Debug format
/// ```
#[macro_export]
macro_rules! trace_error {
    ($msg:expr) => {
        tracing::error!(
            target: "vtr::error",
            vtr_kind = "error",
            "✗ {}", $msg
        )
    };
    // Use tt munching to pass through field specs verbatim to tracing
    // This handles key=value, key=%value, and key=?value
    ($msg:expr, $($fields:tt)+) => {
        tracing::error!(
            target: "vtr::error",
            vtr_kind = "error",
            $($fields)+,
            "✗ {}", $msg
        )
    };
}

/// Create a named scope that groups related trace events
///
/// The scope tracks entry/exit and times the duration.
///
/// # Examples
///
/// ```rust,ignore
/// use vtr::{scope, state};
/// scope!("authentication", {
///     state!("auth", "Pending" => "InProgress");
///     // ... do auth
///     state!("auth", "InProgress" => "Complete");
/// });
/// ```
#[macro_export]
macro_rules! scope {
    ($name:expr, $body:block) => {{
        let _guard = $crate::trace::DepthGuard::new();
        tracing::debug!(
            target: "vtr::scope",
            vtr_kind = "scope_enter",
            scope = $name,
            "→ {}", $name
        );
        let __start = std::time::Instant::now();
        let __result = $body;
        let __elapsed = __start.elapsed();
        tracing::debug!(
            target: "vtr::scope",
            vtr_kind = "scope_exit",
            scope = $name,
            duration_ms = __elapsed.as_millis() as u64,
            "← {} ({:?})", $name, __elapsed
        );
        __result
    }};
}

// Re-export macros at crate level for ergonomics
// These are already exported via #[macro_export] but we document them here
pub use {boundary, checkpoint, decision, effect, scope, state, trace_error};
