//! Declarative macros for VTR test framework
//!
//! Provides the `signal!` macro for emitting signals during tests.

/// Emit a signal to the current VTR test context
///
/// # Syntax
///
/// ```ignore
/// // Minimize direction (lower is better)
/// vtr::signal!("latency_ms", 85.0, target: 100.0, minimize);
///
/// // Maximize direction (higher is better)
/// vtr::signal!("throughput", 1200.0, target: 1000.0, maximize);
///
/// // Target direction (specific value is best)
/// vtr::signal!("precision", 0.95, target: 1.0);
///
/// // With explicit range (use tuple syntax for range)
/// vtr::signal!("coverage", 0.85, range: (0.0, 1.0), target: 0.95, maximize);
/// ```
///
/// # Arguments
///
/// - `name`: Signal name (string literal or expression)
/// - `value`: Current value (expression evaluating to f64)
/// - `target`: Target value (f64)
/// - `direction`: One of `minimize`, `maximize`, or omitted for target
/// - `range`: Optional range bounds (min..max)
///
/// # Example
///
/// ```rust,no_run
/// use vtr::harness::with_context;
///
/// let (_, context) = with_context(|| {
///     let start = std::time::Instant::now();
///
///     // ... do work ...
///     std::thread::sleep(std::time::Duration::from_millis(50));
///
///     let latency = start.elapsed().as_millis() as f64;
///     vtr::signal!("latency_ms", latency, target: 100.0, minimize);
///     vtr::signal!("coverage", 0.92, target: 0.95, maximize);
/// });
///
/// assert_eq!(context.signals.len(), 2);
/// ```
///
/// # Context Requirement
///
/// This macro requires an active VTR context (established by #[vtr::test] or
/// with_context). If no context is active, the signal is silently ignored.
#[macro_export]
macro_rules! signal {
    // minimize direction: lower is better
    ($name:expr, $value:expr, target: $target:expr, minimize) => {
        $crate::harness::emit_signal(
            $crate::ScalarSignal::minimize($name, $value, $target)
        )
    };

    // maximize direction: higher is better
    ($name:expr, $value:expr, target: $target:expr, maximize) => {
        $crate::harness::emit_signal(
            $crate::ScalarSignal::maximize($name, $value, $target)
        )
    };

    // target direction: specific value is best (default)
    ($name:expr, $value:expr, target: $target:expr) => {
        $crate::harness::emit_signal(
            $crate::ScalarSignal::target($name, $value, $target)
        )
    };

    // with range and minimize
    // Note: range syntax requires parentheses around the range expression
    ($name:expr, $value:expr, range: ($min:expr, $max:expr), target: $target:expr, minimize) => {
        $crate::harness::emit_signal(
            $crate::ScalarSignal::with_range(
                $name,
                $value,
                $min,
                $max,
                $target,
                $crate::Direction::Minimize
            )
        )
    };

    // with range and maximize
    ($name:expr, $value:expr, range: ($min:expr, $max:expr), target: $target:expr, maximize) => {
        $crate::harness::emit_signal(
            $crate::ScalarSignal::with_range(
                $name,
                $value,
                $min,
                $max,
                $target,
                $crate::Direction::Maximize
            )
        )
    };

    // with range and target
    ($name:expr, $value:expr, range: ($min:expr, $max:expr), target: $target:expr) => {
        $crate::harness::emit_signal(
            $crate::ScalarSignal::with_range(
                $name,
                $value,
                $min,
                $max,
                $target,
                $crate::Direction::Target($target)
            )
        )
    };
}
