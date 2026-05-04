//! Demo of VTR signal types
//!
//! Run with: cargo run --example signals_demo

use vtr::signals::{
    BinarySignal, Dimension, Direction, GradientSignal, RewardSignal, ScalarSignal, VectorSignal,
};

fn main() {
    println!("=== VTR Signals Demo ===\n");

    // Binary signals
    println!("1. Binary Signals (pass/fail):");
    let pass = BinarySignal::pass("Connection", "established successfully");
    let fail = BinarySignal::fail("Auth", "invalid credentials");
    println!(
        "  {} = {} ({})",
        pass.name(),
        pass.value(),
        pass.reason().unwrap()
    );
    println!(
        "  {} = {} ({})",
        fail.name(),
        fail.value(),
        fail.reason().unwrap()
    );

    // Scalar signals
    println!("\n2. Scalar Signals (continuous metrics):");
    let latency = ScalarSignal::minimize("latency", 85.0, 100.0).with_unit("ms");
    let coverage = ScalarSignal::maximize("coverage", 0.92, 0.95);
    println!(
        "  {} = {:.2} (normalized: {:.2}) - target met: {}",
        latency.name(),
        latency.value(),
        latency.normalized(),
        latency.target_met()
    );
    println!(
        "  {} = {:.2} (normalized: {:.2}) - target met: {}",
        coverage.name(),
        coverage.value(),
        coverage.normalized(),
        coverage.target_met()
    );

    // Vector signals (multi-dimensional)
    println!("\n3. Vector Signals (pareto frontier):");
    let quality = VectorSignal::new("test_quality")
        .dimension(Dimension::maximize("coverage", 0.85, 0.95).with_weight(2.0))
        .dimension(Dimension::minimize("runtime_ms", 150.0, 200.0))
        .dimension(Dimension::minimize("loc", 500.0, 1000.0));
    println!(
        "  {} aggregate score: {:.3}",
        quality.name(),
        quality.normalized()
    );
    println!("  Dimensions: {:?}", quality.values());

    // Gradient signals (improvement tracking)
    println!("\n4. Gradient Signals (change vs baseline):");
    let improvement = GradientSignal::new("latency", 80.0, 100.0, Direction::Minimize);
    println!(
        "  {} improvement: {:.1}ms ({:.1}%)",
        improvement.name(),
        improvement.delta(),
        improvement.delta_percent()
    );
    println!(
        "  Improved: {}, Normalized: {:.3}",
        improvement.improved(),
        improvement.normalized()
    );

    println!("\n=== Demo Complete ===");
}
