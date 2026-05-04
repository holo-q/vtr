//! Demo of VTR tracing system
//!
//! Run with: RUST_LOG=info cargo run --example trace_demo
//!
//! Shows:
//! - Depth markers (→/←) with indentation
//! - Semantic categories (state, decision, boundary, effect, checkpoint)
//! - DepthGuard for automatic depth tracking
//! - scope! macro for named regions

use vtr::trace::{current_depth, DepthGuard};

fn main() {
    // Initialize tracing
    vtr::trace::init();

    println!("=== VTR Trace Demo ===\n");

    // Show depth tracking
    println!("Depth at start: {}", current_depth());

    // Simulate a connection sequence
    simulate_connection();

    println!("\nDepth at end: {}", current_depth());
    println!("\n=== Demo Complete ===");
}

fn simulate_connection() {
    let _guard = DepthGuard::new();
    tracing::info!("→ simulate_connection");

    vtr::state!("connection", "Disconnected" => "Connecting");

    // Nested call
    authenticate();

    vtr::checkpoint!("connection established");
    vtr::state!("connection", "Connecting" => "Connected");

    tracing::info!("← simulate_connection");
}

fn authenticate() {
    let _guard = DepthGuard::new();
    tracing::info!("→ authenticate");

    vtr::boundary!("auth", "verify_credentials");

    vtr::decision!(
        "auth_method",
        condition = "has_cookie",
        chose = "cookie_auth"
    );

    // Simulate reading auth file
    vtr::effect!("io", "read", path = "~/.Xauthority");

    vtr::scope!("credential_check", {
        tracing::debug!("checking credentials...");
        std::thread::sleep(std::time::Duration::from_millis(10));
        tracing::debug!("credentials valid");
    });

    tracing::info!("← authenticate ok");
}
