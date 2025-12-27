use std::cell::RefCell;
use std::time::Instant;
use crate::signals::ScalarSignal;
use crate::trace::TraceSnapshot;

thread_local! {
    static CONTEXT: RefCell<Option<VtrContext>> = RefCell::new(None);
}

/// Thread-local context active during a VTR test
///
/// Collects signals and traces emitted during test execution.
/// Created by `run_test()`, consumed when test completes.
pub struct VtrContext {
    /// Signals emitted via `vtr::signal!()`
    pub signals: Vec<ScalarSignal>,
    /// Trace snapshots (linked to VtrLayer ring buffer)
    pub traces: Vec<TraceSnapshot>,
    /// Test start time
    pub start: Instant,
}

impl VtrContext {
    /// Create a new context
    pub fn new() -> Self {
        Self {
            signals: Vec::new(),
            traces: Vec::new(),
            start: Instant::now(),
        }
    }

    /// Add a signal to the context
    pub fn emit_signal(&mut self, signal: ScalarSignal) {
        self.signals.push(signal);
    }

    /// Get elapsed time since test start
    pub fn elapsed(&self) -> std::time::Duration {
        self.start.elapsed()
    }
}

impl Default for VtrContext {
    fn default() -> Self {
        Self::new()
    }
}

/// Emit a signal to the current test context
///
/// Called by `vtr::signal!()` macro. No-op if not in a test context.
pub fn emit_signal(signal: ScalarSignal) {
    CONTEXT.with(|ctx| {
        if let Some(ref mut context) = *ctx.borrow_mut() {
            context.emit_signal(signal);
        }
    });
}

/// Run a closure with a VtrContext active
///
/// Used by `run_test()` to establish the signal collection context.
pub fn with_context<F, R>(f: F) -> (R, VtrContext)
where
    F: FnOnce() -> R,
{
    let context = VtrContext::new();
    CONTEXT.with(|ctx| {
        *ctx.borrow_mut() = Some(context);
    });

    let result = f();

    let context = CONTEXT.with(|ctx| {
        ctx.borrow_mut().take().unwrap_or_default()
    });

    (result, context)
}

/// Check if a VtrContext is currently active
pub fn has_context() -> bool {
    CONTEXT.with(|ctx| ctx.borrow().is_some())
}
