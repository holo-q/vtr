//! Example demonstrating the signal! macro usage
//!
//! Run with: cargo run --example signal_macro_demo

use std::time::Instant;
use vtr::harness::with_context;

fn main() {
    println!("=== VTR signal! Macro Demo ===\n");

    // Example 1: Performance measurement
    println!("Example 1: Performance Metrics");
    let (_, context) = with_context(|| {
        let start = Instant::now();

        // Simulate some work
        std::thread::sleep(std::time::Duration::from_millis(85));

        let latency = start.elapsed().as_millis() as f64;
        vtr::signal!("latency_ms", latency, target: 100.0, minimize);
    });

    print_signals(&context.signals, "Performance");

    // Example 2: Multiple metrics
    println!("\nExample 2: Multiple Metrics");
    let (_, context) = with_context(|| {
        // Simulate test with multiple dimensions
        vtr::signal!("latency_ms", 85.0, target: 100.0, minimize);
        vtr::signal!("throughput", 1200.0, target: 1000.0, maximize);
        vtr::signal!("coverage", 0.92, target: 0.95, maximize);
        vtr::signal!("memory_mb", 480.0, target: 512.0, minimize);
    });

    print_signals(&context.signals, "Multiple Metrics");

    // Example 3: Expression values
    println!("\nExample 3: Expression Values");
    let config = Config {
        max_latency: 100.0,
        min_coverage: 0.95,
        max_memory: 512.0,
    };

    let (_, context) = with_context(|| {
        let measured = measure_performance();

        vtr::signal!("latency", measured.latency, target: config.max_latency, minimize);
        vtr::signal!("coverage", measured.coverage, target: config.min_coverage, maximize);
        vtr::signal!("memory", measured.memory, target: config.max_memory, minimize);
    });

    print_signals(&context.signals, "Expression Values");

    // Example 4: Target direction (specific value)
    println!("\nExample 4: Target Direction");
    let (_, context) = with_context(|| {
        // Target 60 FPS (16.67ms frame time)
        vtr::signal!("frame_time_ms", 16.5, target: 16.67);

        // Target specific temperature
        vtr::signal!("cpu_temp_c", 65.0, target: 60.0);
    });

    print_signals(&context.signals, "Target Direction");

    // Example 5: With ranges
    println!("\nExample 5: With Ranges");
    let (_, context) = with_context(|| {
        // Coverage always 0..1
        vtr::signal!("coverage", 0.85, range: (0.0, 1.0), target: 0.95, maximize);

        // Score 0..100
        vtr::signal!("score", 42.0, range: (0.0, 100.0), target: 80.0, maximize);
    });

    print_signals(&context.signals, "With Ranges");

    // Example 6: No context (silent no-op)
    println!("\nExample 6: No Context (Silent No-op)");
    vtr::signal!("orphan", 1.0, target: 2.0, minimize);
    println!("Signal emitted outside context - silently ignored (no panic)\n");
}

fn print_signals(signals: &[vtr::ScalarSignal], label: &str) {
    use vtr::signals::RewardSignal;
    println!("--- {} ---", label);
    for signal in signals {
        let normalized = signal.normalized();
        let status = if signal.target_met() { "✓" } else { "✗" };

        println!(
            "  {} {}: {:.2} (target: {:.2}, normalized: {:.3}) {}",
            status,
            signal.name,
            signal.value,
            signal.target,
            normalized,
            format_direction(&signal.direction)
        );
    }
    println!();
}

fn format_direction(dir: &vtr::Direction) -> &str {
    use vtr::Direction;
    match dir {
        Direction::Minimize => "↓",
        Direction::Maximize => "↑",
        Direction::Target(_) => "=",
    }
}

struct Config {
    max_latency: f64,
    min_coverage: f64,
    max_memory: f64,
}

struct Measurement {
    latency: f64,
    coverage: f64,
    memory: f64,
}

fn measure_performance() -> Measurement {
    // Simulate measurement
    Measurement {
        latency: 85.0,
        coverage: 0.92,
        memory: 480.0,
    }
}
