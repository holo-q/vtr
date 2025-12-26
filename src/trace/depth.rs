//! Call depth tracking for visual trace trees
//!
//! VTR traces show execution depth visually using indentation and tree markers.
//! Depth is tracked via thread-local storage and managed by RAII guards.

use std::cell::Cell;

thread_local! {
    /// Current trace depth (0 = top-level)
    ///
    /// Each thread tracks its own call depth independently. This enables
    /// correct depth tracking in multi-threaded applications where different
    /// threads execute different call stacks simultaneously.
    static DEPTH: Cell<u32> = const { Cell::new(0) };
}

/// Get the current trace depth for this thread
///
/// # Examples
///
/// ```
/// use vtr::trace::current_depth;
///
/// assert_eq!(current_depth(), 0); // Top-level
///
/// {
///     let _guard = vtr::trace::DepthGuard::new();
///     assert_eq!(current_depth(), 1); // One level deep
/// }
///
/// assert_eq!(current_depth(), 0); // Back to top-level
/// ```
pub fn current_depth() -> u32 {
    DEPTH.with(|d| d.get())
}

/// Increment the trace depth (internal use)
///
/// Called by DepthGuard on creation. Use DepthGuard instead of calling directly.
fn increment_depth() {
    DEPTH.with(|d| {
        let new_depth = d.get() + 1;
        d.set(new_depth);
    });
}

/// Decrement the trace depth (internal use)
///
/// Called by DepthGuard on drop. Use DepthGuard instead of calling directly.
fn decrement_depth() {
    DEPTH.with(|d| {
        let current = d.get();
        if current > 0 {
            d.set(current - 1);
        }
    });
}

/// RAII guard for managing trace depth
///
/// Increments depth on creation, decrements on drop. This ensures depth
/// is always correctly tracked even when functions early-return or panic.
///
/// # Examples
///
/// ```
/// use vtr::trace::{DepthGuard, current_depth};
///
/// fn traced_function() {
///     let _guard = DepthGuard::new();
///     assert_eq!(current_depth(), 1);
///
///     // Depth automatically decrements when _guard drops
/// }
///
/// traced_function();
/// assert_eq!(current_depth(), 0);
/// ```
#[derive(Debug)]
pub struct DepthGuard;

impl DepthGuard {
    /// Create a new depth guard, incrementing the current depth
    ///
    /// The depth will be decremented when the guard is dropped.
    pub fn new() -> Self {
        increment_depth();
        DepthGuard
    }
}

impl Default for DepthGuard {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for DepthGuard {
    fn drop(&mut self) {
        decrement_depth();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_depth_tracking() {
        assert_eq!(current_depth(), 0);

        {
            let _guard1 = DepthGuard::new();
            assert_eq!(current_depth(), 1);

            {
                let _guard2 = DepthGuard::new();
                assert_eq!(current_depth(), 2);

                {
                    let _guard3 = DepthGuard::new();
                    assert_eq!(current_depth(), 3);
                }

                assert_eq!(current_depth(), 2);
            }

            assert_eq!(current_depth(), 1);
        }

        assert_eq!(current_depth(), 0);
    }

    #[test]
    fn test_depth_guard_drop_on_panic() {
        assert_eq!(current_depth(), 0);

        let result = std::panic::catch_unwind(|| {
            let _guard = DepthGuard::new();
            assert_eq!(current_depth(), 1);
            panic!("test panic");
        });

        assert!(result.is_err());
        // Depth should be restored even after panic
        assert_eq!(current_depth(), 0);
    }

    #[test]
    fn test_nested_scopes() {
        fn level1() {
            let _g = DepthGuard::new();
            assert_eq!(current_depth(), 1);
            level2();
            assert_eq!(current_depth(), 1);
        }

        fn level2() {
            let _g = DepthGuard::new();
            assert_eq!(current_depth(), 2);
            level3();
            assert_eq!(current_depth(), 2);
        }

        fn level3() {
            let _g = DepthGuard::new();
            assert_eq!(current_depth(), 3);
        }

        assert_eq!(current_depth(), 0);
        level1();
        assert_eq!(current_depth(), 0);
    }
}
