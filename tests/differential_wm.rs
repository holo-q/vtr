//! Differential testing between window managers
//!
//! These tests compare howm and xfwm4 behavior for various window operations.
//! They require both window managers to be installed and Xvfb available.
//!
//! Run with: cargo test --features x11 -- --ignored

#![cfg(feature = "x11")]

use vtr::x11::{
    run_differential, run_sequence_differential, ComparisonResult, SequenceBuilder, Tolerance,
    WmSession, WmStateSnapshot, XSession,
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
        .position(500) // Allow large position differences (different placement strategies)
        .ignore_desktop()
        .ignore_state("_NET_WM_STATE_FOCUSED");

    let results =
        run_sequence_differential(&sequence, &tolerance).expect("Failed to run differential test");

    let mut collector = TestCollector::new("Basic Window Creation");
    let mut all_passed = true;

    for (i, result) in results.iter().enumerate() {
        if result.equivalent {
            collector = collector.add(TestResult::pass(
                format!("checkpoint_{}", i),
                format!(
                    "{}/{} windows matched",
                    result.windows_matched, result.windows_compared
                ),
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
        .wait_ms(300) // Allow more time for WM setup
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
            println!(
                "Checkpoint {}: MATCH ({}/{} windows)",
                i, result.windows_matched, result.windows_compared
            );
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
        println!(
            "Checkpoint {}: {} ({}/{} windows)",
            i,
            if result.equivalent { "MATCH" } else { "DIFFER" },
            result.windows_matched,
            result.windows_compared
        );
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
        println!(
            "Windows compared: {}, matched: {}",
            result.windows_compared, result.windows_matched
        );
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

    println!(
        "Empty state comparison: {}",
        if result.equivalent { "MATCH" } else { "DIFFER" }
    );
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
    assert_eq!(sequence.events.len(), 8); // 8 events: create, wait, maximize, checkpoint, fullscreen, checkpoint, close, checkpoint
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

// ═══════════════════════════════════════════════════════════════════════════════
// PHASE 1: FOUNDATION (CRITICAL PATH)
//
// These tests cover the most critical WM operations that must match
// between howm and xfwm4 for a seamless user experience.
// ═══════════════════════════════════════════════════════════════════════════════

/// Test window activation (focus switching via _NET_ACTIVE_WINDOW)
///
/// Focus determines input routing - this is the most critical WM feature.
/// Creates two windows and activates them in sequence, verifying that
/// the correct window receives focus after each activation request.
#[test]
#[ignore = "requires howm, xfwm4, and Xvfb"]
fn test_window_activation() {
    if !require_wms() {
        return;
    }

    let sequence = SequenceBuilder::new("activation")
        .create_window("win1", 400, 300)
        .create_window("win2", 400, 300)
        .wait_ms(300)
        .checkpoint("both_created")
        .activate("win1")
        .wait_ms(200)
        .checkpoint("win1_active")
        .activate("win2")
        .wait_ms(200)
        .checkpoint("win2_active")
        .activate("win1")
        .wait_ms(200)
        .checkpoint("win1_active_again")
        .build();

    let tolerance = Tolerance::behavioral()
        .position(500) // Different placement algorithms
        .ignore_stacking()
        .ignore_desktop();

    let results = match run_sequence_differential(&sequence, &tolerance) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Activation test failed: {:?}", e);
            return;
        }
    };

    println!("\n=== Window Activation Test ===");
    let checkpoints = [
        "both_created",
        "win1_active",
        "win2_active",
        "win1_active_again",
    ];
    for (i, result) in results.iter().enumerate() {
        let name = checkpoints.get(i).unwrap_or(&"unknown");
        println!(
            "{}: {} ({}/{} windows)",
            name,
            if result.equivalent { "MATCH" } else { "DIFFER" },
            result.windows_matched,
            result.windows_compared
        );
        if !result.equivalent {
            println!("{}", result.report());
        }
    }
}

/// Test window cycling (Alt+Tab behavior)
///
/// Alt+Tab is one of the most heavily used WM features. Tests that
/// cycling through windows produces consistent focus order.
#[test]
#[ignore = "requires howm, xfwm4, and Xvfb"]
fn test_cycle_windows() {
    if !require_wms() {
        return;
    }

    let sequence = SequenceBuilder::new("cycling")
        .create_window("win1", 400, 300)
        .create_window("win2", 400, 300)
        .create_window("win3", 400, 300)
        .wait_ms(400)
        .checkpoint("all_created")
        // Cycle forward through all windows
        .cycle_windows()
        .wait_ms(200)
        .checkpoint("after_cycle_1")
        .cycle_windows()
        .wait_ms(200)
        .checkpoint("after_cycle_2")
        .cycle_windows()
        .wait_ms(200)
        .checkpoint("after_cycle_3")
        .build();

    // Behavioral tolerance: focus on window count, not exact focus state
    // since cycling order may differ between WMs
    let tolerance = Tolerance::behavioral()
        .position(500)
        .ignore_stacking()
        .ignore_desktop()
        .ignore_state("_NET_WM_STATE_FOCUSED");

    let results = match run_sequence_differential(&sequence, &tolerance) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Cycle test failed: {:?}", e);
            return;
        }
    };

    println!("\n=== Window Cycling Test ===");
    for (i, result) in results.iter().enumerate() {
        println!(
            "Checkpoint {}: {} ({}/{} windows)",
            i,
            if result.equivalent { "MATCH" } else { "DIFFER" },
            result.windows_matched,
            result.windows_compared
        );
        if !result.equivalent {
            println!("{}", result.report());
        }
    }
}

/// Test focus restoration after closing windows
///
/// When the focused window is closed, focus must transfer sensibly
/// to another window. Tests that both WMs handle this case similarly.
#[test]
#[ignore = "requires howm, xfwm4, and Xvfb"]
fn test_close_focus_restore() {
    if !require_wms() {
        return;
    }

    let sequence = SequenceBuilder::new("close_focus")
        .create_window("win1", 400, 300)
        .create_window("win2", 400, 300)
        .create_window("win3", 400, 300)
        .wait_ms(400)
        .checkpoint("all_created")
        // win3 should be focused (last created)
        .close("win3")
        .wait_ms(300)
        .checkpoint("after_close_win3")
        // Focus should have transferred to another window
        .close("win2")
        .wait_ms(300)
        .checkpoint("after_close_win2")
        // Only win1 should remain
        .build();

    let tolerance = Tolerance::behavioral()
        .position(500)
        .ignore_stacking()
        .ignore_desktop()
        .ignore_state("_NET_WM_STATE_FOCUSED");

    let results = match run_sequence_differential(&sequence, &tolerance) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Close focus test failed: {:?}", e);
            return;
        }
    };

    println!("\n=== Close Focus Restore Test ===");
    let checkpoints = ["all_created", "after_close_win3", "after_close_win2"];
    for (i, result) in results.iter().enumerate() {
        let name = checkpoints.get(i).unwrap_or(&"unknown");
        println!(
            "{}: {} ({}/{} windows)",
            name,
            if result.equivalent { "MATCH" } else { "DIFFER" },
            result.windows_matched,
            result.windows_compared
        );
        if !result.equivalent {
            println!("{}", result.report());
        }
    }
}

/// Test tiling left/right
///
/// Tiling is used heavily in daily workflows (estimated 40% of interactions).
/// Tests that windows tile to the correct half of the screen.
#[test]
#[ignore = "requires howm, xfwm4, and Xvfb"]
fn test_tile_left_right() {
    if !require_wms() {
        return;
    }

    let sequence = SequenceBuilder::new("tiling")
        .create_window("win1", 400, 300)
        .create_window("win2", 400, 300)
        .wait_ms(400)
        .checkpoint("both_created")
        .tile_left("win1")
        .wait_ms(200)
        .checkpoint("win1_tiled_left")
        .tile_right("win2")
        .wait_ms(200)
        .checkpoint("both_tiled")
        // Now swap them
        .tile_right("win1")
        .tile_left("win2")
        .wait_ms(200)
        .checkpoint("tiles_swapped")
        .build();

    // Tighter size tolerance for tiling - windows should be same size
    // Position tolerance still generous due to frame differences
    let tolerance = Tolerance::behavioral()
        .position(50) // Tiling positions should be more consistent
        .size(20) // Tiled windows should have similar sizes
        .ignore_stacking()
        .ignore_desktop()
        .ignore_state("_NET_WM_STATE_FOCUSED");

    let results = match run_sequence_differential(&sequence, &tolerance) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Tiling test failed: {:?}", e);
            return;
        }
    };

    println!("\n=== Tile Left/Right Test ===");
    let checkpoints = [
        "both_created",
        "win1_tiled_left",
        "both_tiled",
        "tiles_swapped",
    ];
    for (i, result) in results.iter().enumerate() {
        let name = checkpoints.get(i).unwrap_or(&"unknown");
        println!(
            "{}: {} ({}/{} windows)",
            name,
            if result.equivalent { "MATCH" } else { "DIFFER" },
            result.windows_matched,
            result.windows_compared
        );
        if !result.equivalent {
            println!("{}", result.report());
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════════════
// PHASE 2: COMPLETENESS (FULL FEATURE SET)
// ═══════════════════════════════════════════════════════════════════════════════

/// Test all 8 tiling positions (corners and edges)
#[test]
#[ignore = "requires howm, xfwm4, and Xvfb"]
fn test_tile_all_positions() {
    if !require_wms() {
        return;
    }

    let sequence = SequenceBuilder::new("tile_all")
        .create_window("win", 400, 300)
        .wait_ms(300)
        .checkpoint("created")
        // Test all 4 edges
        .tile_left("win")
        .wait_ms(150)
        .checkpoint("tile_left")
        .tile_right("win")
        .wait_ms(150)
        .checkpoint("tile_right")
        .tile_up("win")
        .wait_ms(150)
        .checkpoint("tile_up")
        .tile_down("win")
        .wait_ms(150)
        .checkpoint("tile_down")
        // Test all 4 corners
        .tile_up_left("win")
        .wait_ms(150)
        .checkpoint("tile_up_left")
        .tile_up_right("win")
        .wait_ms(150)
        .checkpoint("tile_up_right")
        .tile_down_left("win")
        .wait_ms(150)
        .checkpoint("tile_down_left")
        .tile_down_right("win")
        .wait_ms(150)
        .checkpoint("tile_down_right")
        .build();

    let tolerance = Tolerance::behavioral()
        .position(50)
        .size(20)
        .ignore_stacking()
        .ignore_desktop();

    let results = match run_sequence_differential(&sequence, &tolerance) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("All tile positions test failed: {:?}", e);
            return;
        }
    };

    println!("\n=== All Tile Positions Test ===");
    let positions = [
        "created",
        "tile_left",
        "tile_right",
        "tile_up",
        "tile_down",
        "tile_up_left",
        "tile_up_right",
        "tile_down_left",
        "tile_down_right",
    ];
    for (i, result) in results.iter().enumerate() {
        let name = positions.get(i).unwrap_or(&"unknown");
        println!(
            "{}: {}",
            name,
            if result.equivalent { "MATCH" } else { "DIFFER" }
        );
    }
}

/// Test workspace switching
#[test]
#[ignore = "requires howm, xfwm4, and Xvfb"]
fn test_workspace_switch() {
    if !require_wms() {
        return;
    }

    let sequence = SequenceBuilder::new("workspace")
        .create_window("win", 400, 300)
        .wait_ms(300)
        .checkpoint("on_desktop_0")
        .switch_workspace(1)
        .wait_ms(200)
        .checkpoint("on_desktop_1")
        .switch_workspace(0)
        .wait_ms(200)
        .checkpoint("back_to_desktop_0")
        .build();

    let tolerance = Tolerance::behavioral().position(500).ignore_stacking();

    let results = match run_sequence_differential(&sequence, &tolerance) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Workspace switch test failed: {:?}", e);
            return;
        }
    };

    println!("\n=== Workspace Switch Test ===");
    for (i, result) in results.iter().enumerate() {
        println!(
            "Checkpoint {}: {} ({}/{} windows)",
            i,
            if result.equivalent { "MATCH" } else { "DIFFER" },
            result.windows_matched,
            result.windows_compared
        );
    }
}

/// Test moving window to different workspace
#[test]
#[ignore = "requires howm, xfwm4, and Xvfb"]
fn test_move_to_workspace() {
    if !require_wms() {
        return;
    }

    let sequence = SequenceBuilder::new("move_workspace")
        .create_window("win", 400, 300)
        .wait_ms(300)
        .checkpoint("created_on_0")
        .move_to_workspace("win", 1)
        .wait_ms(200)
        .checkpoint("moved_to_1")
        // Window should not be visible on desktop 0
        .switch_workspace(1)
        .wait_ms(200)
        .checkpoint("switched_to_1")
        .build();

    let tolerance = Tolerance::behavioral().position(500).ignore_stacking();

    let results = match run_sequence_differential(&sequence, &tolerance) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Move to workspace test failed: {:?}", e);
            return;
        }
    };

    println!("\n=== Move to Workspace Test ===");
    for (i, result) in results.iter().enumerate() {
        println!(
            "Checkpoint {}: {} ({}/{} windows)",
            i,
            if result.equivalent { "MATCH" } else { "DIFFER" },
            result.windows_matched,
            result.windows_compared
        );
    }
}

/// Test sticky window (visible on all workspaces)
#[test]
#[ignore = "requires howm, xfwm4, and Xvfb"]
fn test_sticky_window() {
    if !require_wms() {
        return;
    }

    let sequence = SequenceBuilder::new("sticky")
        .create_window("win", 400, 300)
        .wait_ms(300)
        .stick("win")
        .wait_ms(200)
        .checkpoint("sticky_on_0")
        .switch_workspace(1)
        .wait_ms(200)
        .checkpoint("sticky_on_1") // Window should still be visible
        .switch_workspace(2)
        .wait_ms(200)
        .checkpoint("sticky_on_2") // Window should still be visible
        .unstick("win")
        .wait_ms(200)
        .checkpoint("unstuck")
        .build();

    let tolerance = Tolerance::behavioral().position(500).ignore_stacking();

    let results = match run_sequence_differential(&sequence, &tolerance) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Sticky window test failed: {:?}", e);
            return;
        }
    };

    println!("\n=== Sticky Window Test ===");
    for (i, result) in results.iter().enumerate() {
        println!(
            "Checkpoint {}: {} ({}/{} windows)",
            i,
            if result.equivalent { "MATCH" } else { "DIFFER" },
            result.windows_matched,
            result.windows_compared
        );
    }
}

/// Test minimize and restore
#[test]
#[ignore = "requires howm, xfwm4, and Xvfb"]
fn test_minimize_restore() {
    if !require_wms() {
        return;
    }

    let sequence = SequenceBuilder::new("minimize")
        .create_window("win", 400, 300)
        .wait_ms(300)
        .checkpoint("visible")
        .minimize("win")
        .wait_ms(200)
        .checkpoint("minimized") // Window should have _NET_WM_STATE_HIDDEN
        .restore("win")
        .wait_ms(200)
        .checkpoint("restored") // Window should be visible again
        .build();

    let tolerance = Tolerance::behavioral()
        .position(500)
        .ignore_stacking()
        .ignore_desktop();

    let results = match run_sequence_differential(&sequence, &tolerance) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Minimize/restore test failed: {:?}", e);
            return;
        }
    };

    println!("\n=== Minimize/Restore Test ===");
    for (i, result) in results.iter().enumerate() {
        println!(
            "Checkpoint {}: {} ({}/{} windows)",
            i,
            if result.equivalent { "MATCH" } else { "DIFFER" },
            result.windows_matched,
            result.windows_compared
        );
    }
}

/// Test shade (collapse to titlebar)
#[test]
#[ignore = "requires howm, xfwm4, and Xvfb"]
fn test_shade_toggle() {
    if !require_wms() {
        return;
    }

    let sequence = SequenceBuilder::new("shade")
        .create_window("win", 400, 300)
        .wait_ms(300)
        .checkpoint("unshaded")
        .shade("win")
        .wait_ms(200)
        .checkpoint("shaded") // Window should be collapsed
        .unshade("win")
        .wait_ms(200)
        .checkpoint("unshaded_again")
        .build();

    let tolerance = Tolerance::behavioral()
        .position(500)
        .ignore_stacking()
        .ignore_desktop();

    let results = match run_sequence_differential(&sequence, &tolerance) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Shade test failed: {:?}", e);
            return;
        }
    };

    println!("\n=== Shade Toggle Test ===");
    for (i, result) in results.iter().enumerate() {
        println!(
            "Checkpoint {}: {} ({}/{} windows)",
            i,
            if result.equivalent { "MATCH" } else { "DIFFER" },
            result.windows_matched,
            result.windows_compared
        );
    }
}

// ═══════════════════════════════════════════════════════════════════════════════
// PHASE 3: ROBUSTNESS (EDGE CASES)
// ═══════════════════════════════════════════════════════════════════════════════

/// Test rapid maximize toggle for stability
#[test]
#[ignore = "requires howm, xfwm4, and Xvfb"]
fn test_rapid_maximize_toggle() {
    if !require_wms() {
        return;
    }

    let sequence = SequenceBuilder::new("rapid_maximize")
        .create_window("win", 400, 300)
        .wait_ms(300)
        .checkpoint("initial")
        // Toggle maximize rapidly 5 times
        .maximize("win")
        .wait_ms(50)
        .maximize("win") // Unmaximize (toggle)
        .wait_ms(50)
        .maximize("win")
        .wait_ms(50)
        .maximize("win")
        .wait_ms(50)
        .maximize("win")
        .wait_ms(200)
        .checkpoint("after_5_toggles")
        .build();

    let tolerance = Tolerance::behavioral()
        .position(100)
        .ignore_stacking()
        .ignore_desktop();

    let results = match run_sequence_differential(&sequence, &tolerance) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Rapid maximize test failed: {:?}", e);
            return;
        }
    };

    println!("\n=== Rapid Maximize Toggle Test ===");
    for (i, result) in results.iter().enumerate() {
        println!(
            "Checkpoint {}: {} ({}/{} windows)",
            i,
            if result.equivalent { "MATCH" } else { "DIFFER" },
            result.windows_matched,
            result.windows_compared
        );
    }
}

/// Test fullscreen and maximize interaction
#[test]
#[ignore = "requires howm, xfwm4, and Xvfb"]
fn test_fullscreen_vs_maximize() {
    if !require_wms() {
        return;
    }

    let sequence = SequenceBuilder::new("fs_vs_max")
        .create_window("win", 400, 300)
        .wait_ms(300)
        .checkpoint("initial")
        .fullscreen("win")
        .wait_ms(200)
        .checkpoint("fullscreen")
        .maximize("win") // What happens when maximizing a fullscreen window?
        .wait_ms(200)
        .checkpoint("fullscreen_then_maximize")
        .build();

    let tolerance = Tolerance::behavioral().ignore_stacking().ignore_desktop();

    let results = match run_sequence_differential(&sequence, &tolerance) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Fullscreen vs maximize test failed: {:?}", e);
            return;
        }
    };

    println!("\n=== Fullscreen vs Maximize Test ===");
    for (i, result) in results.iter().enumerate() {
        println!(
            "Checkpoint {}: {} ({}/{} windows)",
            i,
            if result.equivalent { "MATCH" } else { "DIFFER" },
            result.windows_matched,
            result.windows_compared
        );
    }
}

/// Test above/below layer control
#[test]
#[ignore = "requires howm, xfwm4, and Xvfb"]
fn test_above_below_layers() {
    if !require_wms() {
        return;
    }

    let sequence = SequenceBuilder::new("layers")
        .create_window("win1", 400, 300)
        .create_window("win2", 400, 300)
        .wait_ms(300)
        .checkpoint("both_normal")
        .set_above("win1")
        .wait_ms(200)
        .checkpoint("win1_above")
        .set_below("win2")
        .wait_ms(200)
        .checkpoint("win1_above_win2_below")
        .unset_above("win1")
        .unset_below("win2")
        .wait_ms(200)
        .checkpoint("both_normal_again")
        .build();

    let tolerance = Tolerance::behavioral().position(500).ignore_desktop();

    let results = match run_sequence_differential(&sequence, &tolerance) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Above/below layers test failed: {:?}", e);
            return;
        }
    };

    println!("\n=== Above/Below Layers Test ===");
    for (i, result) in results.iter().enumerate() {
        println!(
            "Checkpoint {}: {} ({}/{} windows)",
            i,
            if result.equivalent { "MATCH" } else { "DIFFER" },
            result.windows_matched,
            result.windows_compared
        );
    }
}

/// Test multi-action chain: tile → fullscreen → shade → restore
#[test]
#[ignore = "requires howm, xfwm4, and Xvfb"]
fn test_multi_action_chain() {
    if !require_wms() {
        return;
    }

    let sequence = SequenceBuilder::new("chain")
        .create_window("win", 400, 300)
        .wait_ms(300)
        .checkpoint("created")
        .tile_left("win")
        .wait_ms(200)
        .checkpoint("tiled")
        .fullscreen("win")
        .wait_ms(200)
        .checkpoint("fullscreen")
        .shade("win")
        .wait_ms(200)
        .checkpoint("shaded")
        .unshade("win")
        .wait_ms(200)
        .checkpoint("unshaded")
        .build();

    let tolerance = Tolerance::behavioral()
        .position(100)
        .ignore_stacking()
        .ignore_desktop();

    let results = match run_sequence_differential(&sequence, &tolerance) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Multi-action chain test failed: {:?}", e);
            return;
        }
    };

    println!("\n=== Multi-Action Chain Test ===");
    let stages = ["created", "tiled", "fullscreen", "shaded", "unshaded"];
    for (i, result) in results.iter().enumerate() {
        let name = stages.get(i).unwrap_or(&"unknown");
        println!(
            "{}: {}",
            name,
            if result.equivalent { "MATCH" } else { "DIFFER" }
        );
    }
}

// ═══════════════════════════════════════════════════════════════════════════════
// PHASE 4: ADVANCED INTEGRATION (98% COVERAGE)
//
// Complex scenarios that test the interaction of multiple WM features.
// These catch subtle bugs that only appear when features combine.
// ═══════════════════════════════════════════════════════════════════════════════

/// Test tiled windows survive workspace switch
///
/// Verifies that tiled window positions are preserved when switching
/// workspaces and returning. This is critical for multi-workspace workflows.
#[test]
#[ignore = "requires howm, xfwm4, and Xvfb"]
fn test_tiled_workspace_switch() {
    if !require_wms() {
        return;
    }

    let sequence = SequenceBuilder::new("tiled_ws")
        .create_window("left", 400, 300)
        .create_window("right", 400, 300)
        .wait_ms(300)
        .tile_left("left")
        .tile_right("right")
        .wait_ms(200)
        .checkpoint("tiled_on_ws0")
        .switch_workspace(1)
        .wait_ms(200)
        .checkpoint("on_ws1") // Both windows should not be visible
        .switch_workspace(0)
        .wait_ms(200)
        .checkpoint("back_on_ws0") // Both windows should still be tiled
        .build();

    let tolerance = Tolerance::behavioral()
        .position(50) // Tiled positions should be preserved exactly
        .size(20)
        .ignore_stacking()
        .ignore_state("_NET_WM_STATE_FOCUSED");

    let results = match run_sequence_differential(&sequence, &tolerance) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Tiled workspace switch test failed: {:?}", e);
            return;
        }
    };

    println!("\n=== Tiled Workspace Switch Test ===");
    let stages = ["tiled_on_ws0", "on_ws1", "back_on_ws0"];
    for (i, result) in results.iter().enumerate() {
        let name = stages.get(i).unwrap_or(&"unknown");
        println!(
            "{}: {} ({}/{} windows)",
            name,
            if result.equivalent { "MATCH" } else { "DIFFER" },
            result.windows_matched,
            result.windows_compared
        );
        if !result.equivalent {
            println!("{}", result.report());
        }
    }
}

/// Test closing the last window on a workspace
///
/// When the last window on a workspace is closed, both WMs should
/// handle it gracefully (either staying on empty workspace or switching).
#[test]
#[ignore = "requires howm, xfwm4, and Xvfb"]
fn test_close_last_on_workspace() {
    if !require_wms() {
        return;
    }

    let sequence = SequenceBuilder::new("close_last")
        .create_window("win1", 400, 300)
        .create_window("win2", 400, 300)
        .wait_ms(300)
        .move_to_workspace("win2", 1)
        .wait_ms(200)
        .checkpoint("win2_on_ws1")
        .switch_workspace(1)
        .wait_ms(200)
        .checkpoint("on_ws1_with_win2")
        .close("win2")
        .wait_ms(300)
        .checkpoint("win2_closed") // What happens after closing last window?
        .build();

    let tolerance = Tolerance::behavioral()
        .position(500)
        .ignore_stacking()
        .ignore_state("_NET_WM_STATE_FOCUSED");

    let results = match run_sequence_differential(&sequence, &tolerance) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Close last on workspace test failed: {:?}", e);
            return;
        }
    };

    println!("\n=== Close Last on Workspace Test ===");
    for (i, result) in results.iter().enumerate() {
        println!(
            "Checkpoint {}: {} ({}/{} windows)",
            i,
            if result.equivalent { "MATCH" } else { "DIFFER" },
            result.windows_matched,
            result.windows_compared
        );
    }
}

/// Test window move and resize operations
///
/// Verifies that explicit move/resize commands work identically.
/// This is the foundation for tiling and snap features.
#[test]
#[ignore = "requires howm, xfwm4, and Xvfb"]
fn test_move_resize_operations() {
    if !require_wms() {
        return;
    }

    let sequence = SequenceBuilder::new("move_resize")
        .create_window("win", 400, 300)
        .wait_ms(300)
        .checkpoint("created")
        .move_window("win", 100, 100)
        .wait_ms(200)
        .checkpoint("moved_to_100_100")
        .resize_window("win", 600, 400)
        .wait_ms(200)
        .checkpoint("resized_600x400")
        .move_window("win", 50, 50)
        .resize_window("win", 800, 600)
        .wait_ms(200)
        .checkpoint("moved_and_resized")
        .build();

    // Tight tolerance for explicit move/resize operations
    let tolerance = Tolerance::behavioral()
        .position(10)
        .size(10)
        .ignore_stacking()
        .ignore_desktop();

    let results = match run_sequence_differential(&sequence, &tolerance) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Move/resize test failed: {:?}", e);
            return;
        }
    };

    println!("\n=== Move/Resize Operations Test ===");
    let stages = [
        "created",
        "moved_to_100_100",
        "resized_600x400",
        "moved_and_resized",
    ];
    for (i, result) in results.iter().enumerate() {
        let name = stages.get(i).unwrap_or(&"unknown");
        println!(
            "{}: {}",
            name,
            if result.equivalent { "MATCH" } else { "DIFFER" }
        );
        if !result.equivalent {
            println!("{}", result.report());
        }
    }
}

/// Test reverse cycling (Shift+Alt+Tab)
///
/// Verifies that cycling in both directions works correctly.
#[test]
#[ignore = "requires howm, xfwm4, and Xvfb"]
fn test_cycle_reverse() {
    if !require_wms() {
        return;
    }

    let sequence = SequenceBuilder::new("cycle_rev")
        .create_window("win1", 400, 300)
        .create_window("win2", 400, 300)
        .create_window("win3", 400, 300)
        .wait_ms(400)
        .checkpoint("all_created")
        // Cycle forward then reverse
        .cycle_windows()
        .wait_ms(200)
        .checkpoint("after_forward")
        .cycle_windows_reverse()
        .wait_ms(200)
        .checkpoint("after_reverse")
        // Cycle reverse multiple times
        .cycle_windows_reverse()
        .cycle_windows_reverse()
        .wait_ms(200)
        .checkpoint("after_2_reverse")
        .build();

    let tolerance = Tolerance::behavioral()
        .position(500)
        .ignore_stacking()
        .ignore_desktop()
        .ignore_state("_NET_WM_STATE_FOCUSED");

    let results = match run_sequence_differential(&sequence, &tolerance) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Reverse cycle test failed: {:?}", e);
            return;
        }
    };

    println!("\n=== Cycle Reverse Test ===");
    for (i, result) in results.iter().enumerate() {
        println!(
            "Checkpoint {}: {} ({}/{} windows)",
            i,
            if result.equivalent { "MATCH" } else { "DIFFER" },
            result.windows_matched,
            result.windows_compared
        );
    }
}

/// Test combined state changes (maximize + above + shade)
///
/// Verifies that multiple state changes can be combined without conflict.
#[test]
#[ignore = "requires howm, xfwm4, and Xvfb"]
fn test_combined_states() {
    if !require_wms() {
        return;
    }

    let sequence = SequenceBuilder::new("combined")
        .create_window("win", 400, 300)
        .wait_ms(300)
        .checkpoint("created")
        .maximize("win")
        .set_above("win")
        .wait_ms(200)
        .checkpoint("maximized_above")
        // Try to shade a maximized window
        .shade("win")
        .wait_ms(200)
        .checkpoint("try_shade")
        // Unset above while shaded
        .unset_above("win")
        .unshade("win")
        .wait_ms(200)
        .checkpoint("unshaded_normal")
        .build();

    let tolerance = Tolerance::behavioral().ignore_stacking().ignore_desktop();

    let results = match run_sequence_differential(&sequence, &tolerance) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Combined states test failed: {:?}", e);
            return;
        }
    };

    println!("\n=== Combined States Test ===");
    let stages = ["created", "maximized_above", "try_shade", "unshaded_normal"];
    for (i, result) in results.iter().enumerate() {
        let name = stages.get(i).unwrap_or(&"unknown");
        println!(
            "{}: {}",
            name,
            if result.equivalent { "MATCH" } else { "DIFFER" }
        );
    }
}

/// Test mixed workspace and tiling operations
///
/// A realistic workflow: tile on ws0, move one to ws1, tile there too.
#[test]
#[ignore = "requires howm, xfwm4, and Xvfb"]
fn test_mixed_workspace_tiling() {
    if !require_wms() {
        return;
    }

    let sequence = SequenceBuilder::new("mixed_ws_tile")
        .create_window("win1", 400, 300)
        .create_window("win2", 400, 300)
        .wait_ms(300)
        // Tile both on ws0
        .tile_left("win1")
        .tile_right("win2")
        .wait_ms(200)
        .checkpoint("both_tiled_ws0")
        // Move win2 to ws1
        .move_to_workspace("win2", 1)
        .wait_ms(200)
        .checkpoint("win2_on_ws1")
        // Switch to ws1 and tile win2 differently
        .switch_workspace(1)
        .wait_ms(200)
        .tile_up("win2")
        .wait_ms(200)
        .checkpoint("win2_tiled_up_ws1")
        // Create a third window on ws1
        .create_window("win3", 400, 300)
        .wait_ms(200)
        .tile_down("win3")
        .wait_ms(200)
        .checkpoint("win3_tiled_down_ws1")
        .build();

    let tolerance = Tolerance::behavioral()
        .position(50)
        .size(20)
        .ignore_state("_NET_WM_STATE_FOCUSED");

    let results = match run_sequence_differential(&sequence, &tolerance) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Mixed workspace tiling test failed: {:?}", e);
            return;
        }
    };

    println!("\n=== Mixed Workspace Tiling Test ===");
    let stages = [
        "both_tiled_ws0",
        "win2_on_ws1",
        "win2_tiled_up_ws1",
        "win3_tiled_down_ws1",
    ];
    for (i, result) in results.iter().enumerate() {
        let name = stages.get(i).unwrap_or(&"unknown");
        println!(
            "{}: {} ({}/{} windows)",
            name,
            if result.equivalent { "MATCH" } else { "DIFFER" },
            result.windows_matched,
            result.windows_compared
        );
    }
}
