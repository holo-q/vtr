//! Example: VTR trace initialization
//!
//! Demonstrates how to initialize the VTR tracing system.
//!
//! Run with:
//!   cargo run --example trace_init
//!
//! With verbose logging:
//!   RUST_LOG=debug cargo run --example trace_init

fn main() {
    // Initialize VTR tracing system with default capacity (10,000 events)
    vtr::trace::init();

    println!("VTR Trace System Initialized\n");
    println!("═══════════════════════════════════════════════════════════");
    println!("Testing basic tracing functionality:\n");

    // Use standard tracing macros
    tracing::info!("Application started");
    tracing::debug!("Debug information (only visible with RUST_LOG=debug)");
    tracing::warn!("Warning message");

    simulate_operation();

    tracing::info!("Application shutting down");

    println!("\n═══════════════════════════════════════════════════════════");
    println!("✓ VTR trace initialization successful");
    println!("\nNOTE: VTR semantic macros (state!, decision!, etc.) are");
    println!("      available but have known ambiguity issues being fixed.");
    println!("      For now, use standard tracing::info!/debug!/warn! macros.");
}

#[tracing::instrument]
fn simulate_operation() {
    tracing::info!("Starting simulated operation");

    tracing::debug!("Simulating some work...");

    println!("  → Simulated operation executing...");

    tracing::info!("Operation completed successfully");
}
