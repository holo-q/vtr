//! Basic integration test for VTR harness
//!
//! This test verifies that the harness types and context work correctly
//! independently of the proc-macro implementation.

use vtr::harness::{emit_signal, with_context, VtrTestResult};
use vtr::signals::{RewardSignal, ScalarSignal};

#[test]
fn context_collects_signals() {
    // Run a closure with a VtrContext active
    let ((), context) = with_context(|| {
        // Emit signals within the context
        emit_signal(ScalarSignal::maximize("test_metric", 75.0, 100.0));
        emit_signal(ScalarSignal::minimize("latency", 50.0, 100.0));
    });

    // Verify signals were collected
    assert_eq!(context.signals.len(), 2, "Expected 2 signals");
    assert_eq!(context.signals[0].name(), "test_metric");
    assert_eq!(context.signals[1].name(), "latency");

    // Verify signal values
    assert_eq!(context.signals[0].value(), 75.0);
    assert_eq!(context.signals[1].value(), 50.0);
}

#[test]
fn result_builders_work() {
    // Test passing result builder
    let pass = VtrTestResult::pass().with_duration(std::time::Duration::from_millis(100));

    assert!(pass.passed, "Result should be passing");
    assert_eq!(pass.duration.as_millis(), 100);
    assert!(pass.error.is_none(), "Passing test should have no error");

    // Test failing result builder
    let fail = VtrTestResult::fail("something went wrong");

    assert!(!fail.passed, "Result should be failing");
    assert_eq!(fail.error, Some("something went wrong".to_string()));
}

#[test]
fn report_calculates_score() {
    use vtr::harness::VtrReport;

    let mut report = VtrReport::new();

    // All passing, no signals = 1.0
    report.add_result("test1".to_string(), VtrTestResult::pass());
    report.add_result("test2".to_string(), VtrTestResult::pass());
    assert_eq!(
        report.aggregate_score(),
        1.0,
        "All passing should score 1.0"
    );

    // One failing test = 2/3 = 0.666...
    report.add_result("test3".to_string(), VtrTestResult::fail("oops"));
    let score = report.aggregate_score();
    assert!(
        (score - 0.666).abs() < 0.01,
        "Expected ~0.666, got {}",
        score
    );
}

#[test]
fn report_with_signals() {
    use vtr::harness::VtrReport;

    let mut report = VtrReport::new();

    // Create a result with signals
    let ((), context) = with_context(|| {
        emit_signal(ScalarSignal::maximize("coverage", 0.85, 0.95));
    });

    let result = VtrTestResult::pass()
        .with_signals(context.signals)
        .with_duration(std::time::Duration::from_millis(50));

    report.add_result("test_with_signal".to_string(), result);

    // Aggregate score should be based on signal normalization
    let score = report.aggregate_score();
    assert!(
        score > 0.0 && score <= 1.0,
        "Score should be in [0,1], got {}",
        score
    );
}

#[test]
fn context_tracks_elapsed_time() {
    use std::thread;
    use std::time::Duration;

    let (_result, context) = with_context(|| {
        thread::sleep(Duration::from_millis(10));
    });

    let elapsed = context.elapsed();
    assert!(
        elapsed >= Duration::from_millis(10),
        "Elapsed time should be at least 10ms, got {:?}",
        elapsed
    );
}

#[test]
fn multiple_signals_in_context() {
    let ((), context) = with_context(|| {
        // Emit multiple signals of different types
        for i in 0..5 {
            emit_signal(ScalarSignal::maximize(
                &format!("metric_{}", i),
                i as f64 * 10.0,
                50.0,
            ));
        }
    });

    assert_eq!(context.signals.len(), 5, "Expected 5 signals");

    // Verify each signal has correct value
    for (i, signal) in context.signals.iter().enumerate() {
        assert_eq!(signal.value(), i as f64 * 10.0);
        assert_eq!(signal.name(), format!("metric_{}", i));
    }
}
