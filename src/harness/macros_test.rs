//! Tests for the signal! macro

#[cfg(test)]
mod tests {
    use crate::harness::with_context;
    use crate::signal;

    #[test]
    fn test_signal_macro_minimize() {
        let (_, context) = with_context(|| {
            // Test minimize direction
            signal!("latency", 85.0, target: 100.0, minimize);
        });

        assert_eq!(context.signals.len(), 1);
        let signal = &context.signals[0];
        assert_eq!(signal.name, "latency");
        assert_eq!(signal.value, 85.0);
        assert_eq!(signal.target, 100.0);
    }

    #[test]
    fn test_signal_macro_maximize() {
        let (_, context) = with_context(|| {
            // Test maximize direction
            signal!("coverage", 0.92, target: 0.95, maximize);
        });

        assert_eq!(context.signals.len(), 1);
        let signal = &context.signals[0];
        assert_eq!(signal.name, "coverage");
        assert_eq!(signal.value, 0.92);
        assert_eq!(signal.target, 0.95);
    }

    #[test]
    fn test_signal_macro_target() {
        let (_, context) = with_context(|| {
            // Test target direction (default)
            signal!("precision", 0.95, target: 1.0);
        });

        assert_eq!(context.signals.len(), 1);
        let signal = &context.signals[0];
        assert_eq!(signal.name, "precision");
        assert_eq!(signal.value, 0.95);
        assert_eq!(signal.target, 1.0);
    }

    #[test]
    fn test_signal_macro_with_range() {
        let (_, context) = with_context(|| {
            // Test with range
            signal!("coverage", 0.85, range: (0.0, 1.0), target: 0.95, maximize);
        });

        assert_eq!(context.signals.len(), 1);
        let signal = &context.signals[0];
        assert_eq!(signal.name, "coverage");
        assert_eq!(signal.value, 0.85);
        assert_eq!(signal.target, 0.95);
    }

    #[test]
    fn test_signal_macro_multiple_signals() {
        let (_, context) = with_context(|| {
            // Test multiple signals in one context
            signal!("latency_ms", 85.0, target: 100.0, minimize);
            signal!("throughput", 1200.0, target: 1000.0, maximize);
            signal!("precision", 0.95, target: 1.0);
        });

        assert_eq!(context.signals.len(), 3);
        assert_eq!(context.signals[0].name, "latency_ms");
        assert_eq!(context.signals[1].name, "throughput");
        assert_eq!(context.signals[2].name, "precision");
    }

    #[test]
    fn test_signal_macro_with_expressions() {
        let (_, context) = with_context(|| {
            // Test with expression values
            let latency = 85.0;
            let target = 100.0;
            signal!("latency", latency, target: target, minimize);
        });

        assert_eq!(context.signals.len(), 1);
        let signal = &context.signals[0];
        assert_eq!(signal.value, 85.0);
        assert_eq!(signal.target, 100.0);
    }

    #[test]
    fn test_signal_macro_without_context() {
        // Should not panic when no context active
        signal!("test", 1.0, target: 2.0, minimize);
    }
}
