//! Differential testing between window managers
//!
//! These tests compare howm and xfwm4 behavior for various window operations.
//! They require both window managers to be installed and Xvfb available.
//!
//! Run with: cargo test --features x11 -- --ignored

use vtr::x11::{
    run_differential, run_sequence_differential,
    SequenceBuilder, Tolerance, ComparisonResult,
    XSession, WmSession, WmStateSnapshot,
};
use vtr::{TestCollector, TestResult};

/// Check if a window manager binary is available
fn wm_available(name: &str) -> bool {
    std::process::Command::new("which")
        .arg(name)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Check if Xvfb is available
fn xvfb_available() -> bool {
    std::process::Command::new("which")
        .arg("Xvfb")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Skip test if prerequisites not met
fn require_wms() -> bool {
    if !xvfb_available() {
        eprintln!("Skipping: Xvfb not available");
        return false;
    }
    if !wm_available("howm") {
        eprintln!("Skipping: howm not available");
        return false;
    }
    if !wm_available("xfwm4") {
        eprintln!("Skipping: xfwm4 not available");
        return false;
    }
    true
}

/// Test basic window creation and state capture
///
/// Creates a single window, verifies both WMs handle it similarly.
#[test]
#[ignore = "requires howm, xfwm4, and Xvfb"]
fn test_basic_window_creation() {
    if !require_wms() {
        return;
    }

    let sequence = SequenceBuilder::new("basic_window")
        .create_window("test", 640, 480)
        .wait_ms(200)
        .checkpoint("created")
        .build();

    let tolerance = Tolerance::relaxed();
    let results = run_sequence_differential(&sequence, &tolerance)
        .expect("Failed to run differential test");

    let mut collector = TestCollector::new("Basic Window Creation");
    let mut all_passed = true;

    for (i, result) in results.iter().enumerate() {
        if result.equivalent {
            collector = collector.add(TestResult::pass(
                format!("checkpoint_{}", i),
                format!("{}/{} windows matched", result.windows_matched, result.windows_compared),
            ));
        } else {
            collector = collector.add(TestResult::fail(
                format!("checkpoint_{}", i),
                result.report(),
            ));
            all_passed = false;
        }
    }

    let results = collector.finish();
    results.print();

    assert!(all_passed, "Differential test failed - states don't match");
}

/// Test window maximize operation
///
/// Creates a window, maximizes it, compares resulting state.
#[test]
#[ignore = "requires howm, xfwm4, and Xvfb"]
fn test_window_maximize() {
    if !require_wms() {
        return;
    }

    let sequence = SequenceBuilder::new("maximize")
        .create_window("test", 640, 480)
        .wait_ms(200)
        .checkpoint("initial")
        .maximize("test")
        .wait_ms(200)
        .checkpoint("maximized")
        .build();

    let tolerance = Tolerance::relaxed();
    let results = run_sequence_differential(&sequence, &tolerance)
        .expect("Failed to run differential test");

    // Initial state should match
    assert!(results[0].equivalent, "Initial state mismatch:\n{}", results[0].report());

    // Maximized state should match
    assert!(results[1].equivalent, "Maximized state mismatch:\n{}", results[1].report());
}

/// Test window fullscreen operation
#[test]
#[ignore = "requires howm, xfwm4, and Xvfb"]
fn test_window_fullscreen() {
    if !require_wms() {
        return;
    }

    let sequence = SequenceBuilder::new("fullscreen")
        .create_window("test", 640, 480)
        .wait_ms(200)
        .checkpoint("initial")
        .fullscreen("test")
        .wait_ms(200)
        .checkpoint("fullscreen")
        .build();

    let tolerance = Tolerance::relaxed();
    let results = run_sequence_differential(&sequence, &tolerance)
        .expect("Failed to run differential test");

    for (i, result) in results.iter().enumerate() {
        assert!(result.equivalent,
            "Checkpoint {} mismatch:\n{}", i, result.report());
    }
}

/// Test multiple windows with stacking
#[test]
#[ignore = "requires howm, xfwm4, and Xvfb"]
fn test_multiple_windows() {
    if !require_wms() {
        return;
    }

    let sequence = SequenceBuilder::new("multi_window")
        .create_window("win1", 400, 300)
        .wait_ms(100)
        .create_window("win2", 400, 300)
        .wait_ms(100)
        .create_window("win3", 400, 300)
        .wait_ms(200)
        .checkpoint("all_created")
        .build();

    // Use tolerance that ignores stacking order since it may differ
    let tolerance = Tolerance {
        ignore_stacking: true,
        ..Tolerance::relaxed()
    };

    let results = run_sequence_differential(&sequence, &tolerance)
        .expect("Failed to run differential test");

    assert!(results[0].equivalent,
        "Multi-window state mismatch:\n{}", results[0].report());
}

/// Test using run_differential with custom test function
#[test]
#[ignore = "requires howm, xfwm4, and Xvfb"]
fn test_custom_differential() {
    if !require_wms() {
        return;
    }

    let result = run_differential(
        |_session, wm| {
            // Just capture initial empty state
            std::thread::sleep(std::time::Duration::from_millis(100));
            wm.capture_state()
        },
        Tolerance::strict(),
    ).expect("Failed to run differential test");

    assert!(result.equivalent,
        "Empty state mismatch:\n{}", result.report());
}

/// Simple unit test for SequenceBuilder (doesn't require WMs)
#[test]
fn test_sequence_builder_unit() {
    let sequence = SequenceBuilder::new("test")
        .create_window("win1", 640, 480)
        .wait_ms(100)
        .maximize("win1")
        .checkpoint("after_maximize")
        .fullscreen("win1")
        .checkpoint("after_fullscreen")
        .close("win1")
        .checkpoint("after_close")
        .build();

    assert_eq!(sequence.name, "test");
    assert_eq!(sequence.events.len(), 7);
}

/// Test Tolerance configurations (doesn't require WMs)
#[test]
fn test_tolerance_presets() {
    let strict = Tolerance::strict();
    assert_eq!(strict.position, 0);
    assert_eq!(strict.size, 0);
    assert!(!strict.ignore_stacking);

    let relaxed = Tolerance::relaxed();
    assert!(relaxed.position > 0);
    assert!(relaxed.size > 0);

    let custom = Tolerance {
        position: 10,
        size: 5,
        ignore_frame_diff: true,
        ignore_stacking: true,
        ignore_desktop: false,
        ignore_states: vec!["_NET_WM_STATE_FOCUSED".to_string()],
    };
    assert_eq!(custom.position, 10);
    assert_eq!(custom.ignore_states.len(), 1);
}
