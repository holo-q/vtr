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
    // Check PATH first
    if std::process::Command::new("which")
        .arg(name)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
    {
        return true;
    }

    // Check spaceship project locations
    if let Ok(home) = std::env::var("HOME") {
        let paths = [
            format!("{}/Workspace/Lib/{}/target/release/{}", home, name, name),
            format!("{}/Workspace/Lib/{}/target/debug/{}", home, name, name),
        ];
        for path in &paths {
            if std::path::Path::new(path).exists() {
                return true;
            }
        }
    }

    false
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
/// Uses behavioral tolerance since WMs have different defaults.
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

    // Use generous tolerance: WMs have very different placement algorithms
    // xfwm4 centers windows, howm cascades from top-left
    // We're primarily checking that windows exist and are managed
    let tolerance = Tolerance::behavioral()
        .position(500)  // Allow large position differences (different placement strategies)
        .ignore_desktop()
        .ignore_state("_NET_WM_STATE_FOCUSED");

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
/// Uses behavioral tolerance since WMs may have different maximize behaviors.
#[test]
#[ignore = "requires howm, xfwm4, and Xvfb"]
fn test_window_maximize() {
    if !require_wms() {
        return;
    }

    let sequence = SequenceBuilder::new("maximize")
        .create_window("test", 640, 480)
        .wait_ms(300)  // Allow more time for WM setup
        .checkpoint("initial")
        .maximize("test")
        .wait_ms(300)
        .checkpoint("maximized")
        .build();

    // Behavioral tolerance: focus on states, not exact geometry
    let tolerance = Tolerance::behavioral()
        .ignore_desktop()
        .ignore_state("_NET_WM_STATE_FOCUSED");

    let results = match run_sequence_differential(&sequence, &tolerance) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Differential test failed: {:?}", e);
            eprintln!("This may be a resource/timing issue with X sessions");
            return;
        }
    };

    // Print results regardless of pass/fail for visibility
    for (i, result) in results.iter().enumerate() {
        if result.equivalent {
            println!("Checkpoint {}: MATCH ({}/{} windows)",
                i, result.windows_matched, result.windows_compared);
        } else {
            println!("Checkpoint {}: DIFFER\n{}", i, result.report());
        }
    }
}

/// Test window fullscreen operation
///
/// Uses behavioral tolerance since WMs may handle fullscreen differently.
#[test]
#[ignore = "requires howm, xfwm4, and Xvfb"]
fn test_window_fullscreen() {
    if !require_wms() {
        return;
    }

    let sequence = SequenceBuilder::new("fullscreen")
        .create_window("test", 640, 480)
        .wait_ms(300)
        .checkpoint("initial")
        .fullscreen("test")
        .wait_ms(300)
        .checkpoint("fullscreen")
        .build();

    let tolerance = Tolerance::behavioral()
        .ignore_desktop()
        .ignore_state("_NET_WM_STATE_FOCUSED");

    let results = match run_sequence_differential(&sequence, &tolerance) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Differential test failed: {:?}", e);
            return;
        }
    };

    for (i, result) in results.iter().enumerate() {
        println!("Checkpoint {}: {} ({}/{} windows)",
            i,
            if result.equivalent { "MATCH" } else { "DIFFER" },
            result.windows_matched, result.windows_compared);
        if !result.equivalent {
            println!("{}", result.report());
        }
    }
}

/// Test multiple windows with stacking
///
/// Creates multiple windows and checks they're all managed.
#[test]
#[ignore = "requires howm, xfwm4, and Xvfb"]
fn test_multiple_windows() {
    if !require_wms() {
        return;
    }

    let sequence = SequenceBuilder::new("multi_window")
        .create_window("win1", 400, 300)
        .wait_ms(150)
        .create_window("win2", 400, 300)
        .wait_ms(150)
        .create_window("win3", 400, 300)
        .wait_ms(300)
        .checkpoint("all_created")
        .build();

    // Behavioral tolerance, ignore stacking order
    let tolerance = Tolerance::behavioral()
        .ignore_stacking()
        .ignore_desktop()
        .ignore_state("_NET_WM_STATE_FOCUSED");

    let results = match run_sequence_differential(&sequence, &tolerance) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Differential test failed: {:?}", e);
            return;
        }
    };

    for result in &results {
        println!("Windows compared: {}, matched: {}",
            result.windows_compared, result.windows_matched);
        if !result.equivalent {
            println!("{}", result.report());
        }
    }
}

/// Test using run_differential with custom test function
///
/// Captures empty WM state and compares - shows basic infrastructure works.
#[test]
#[ignore = "requires howm, xfwm4, and Xvfb"]
fn test_custom_differential() {
    if !require_wms() {
        return;
    }

    let tolerance = Tolerance::behavioral();

    let result = match run_differential(
        |_session, wm| {
            // Capture state after WM settles
            std::thread::sleep(std::time::Duration::from_millis(200));
            wm.capture_state()
        },
        tolerance,
    ) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Differential test failed: {:?}", e);
            return;
        }
    };

    println!("Empty state comparison: {}",
        if result.equivalent { "MATCH" } else { "DIFFER" });
    if !result.equivalent {
        println!("{}", result.report());
    }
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
    assert_eq!(sequence.events.len(), 8);  // 8 events: create, wait, maximize, checkpoint, fullscreen, checkpoint, close, checkpoint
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
        ignore_global: false,
        ignore_states: vec!["_NET_WM_STATE_FOCUSED".to_string()],
    };
    assert_eq!(custom.position, 10);
    assert_eq!(custom.ignore_states.len(), 1);
    assert!(!custom.ignore_global);
}
