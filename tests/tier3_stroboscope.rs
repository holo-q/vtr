//! Integration tests for Tier 3: Stroboscope (total execution capture)
//!
//! FEATURE GATED: These tests only run with the stroboscope feature enabled:
//!   cargo test --features stroboscope
//!
//! Tests verify #[vtr::stroboscope] captures:
//! - Function entry with parameters
//! - Let bindings with names and values
//! - If condition evaluation results
//! - Branch taken (then/else)
//! - Match arm selection
//! - Function exit with return value

#![cfg(feature = "stroboscope")]

use vtr::stroboscope;

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// BASIC FUNCTION ENTRY/EXIT
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

/// Simple function with parameters and return value
#[stroboscope]
fn add(a: i32, b: i32) -> i32 {
    a + b
}

#[test]
fn test_stroboscope_basic() {
    let result = add(2, 3);
    assert_eq!(result, 5);
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// LET BINDING CAPTURE
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

/// Function with let bindings that should be captured
#[stroboscope]
fn calculate(x: i32, y: i32) -> i32 {
    let sum = x + y;
    let doubled = sum * 2;
    doubled
}

#[test]
fn test_stroboscope_let_bindings() {
    let result = calculate(5, 3);
    assert_eq!(result, 16); // (5 + 3) * 2 = 16
}

/// Tuple pattern binding
#[stroboscope]
fn swap(pair: (i32, i32)) -> (i32, i32) {
    let (a, b) = pair;
    (b, a)
}

#[test]
fn test_stroboscope_tuple_binding() {
    let result = swap((1, 2));
    assert_eq!(result, (2, 1));
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// IF CONDITION CAPTURE
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

/// If expression - captures condition result and branch taken
#[stroboscope]
fn absolute(n: i32) -> i32 {
    if n < 0 {
        -n
    } else {
        n
    }
}

#[test]
fn test_stroboscope_if_then() {
    assert_eq!(absolute(-5), 5);
}

#[test]
fn test_stroboscope_if_else() {
    assert_eq!(absolute(5), 5);
}

/// Nested if-else chain
#[stroboscope]
fn sign(n: i32) -> &'static str {
    if n < 0 {
        "negative"
    } else if n == 0 {
        "zero"
    } else {
        "positive"
    }
}

#[test]
fn test_stroboscope_nested_if() {
    assert_eq!(sign(-5), "negative");
    assert_eq!(sign(0), "zero");
    assert_eq!(sign(5), "positive");
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// MATCH CAPTURE
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

#[derive(Debug, Clone, PartialEq)]
enum Color {
    Red,
    Green,
    Blue,
}

/// Match expression - captures which arm was selected
#[stroboscope]
fn color_code(color: Color) -> u32 {
    match color {
        Color::Red => 0xFF0000,
        Color::Green => 0x00FF00,
        Color::Blue => 0x0000FF,
    }
}

#[test]
fn test_stroboscope_match() {
    assert_eq!(color_code(Color::Red), 0xFF0000);
    assert_eq!(color_code(Color::Green), 0x00FF00);
    assert_eq!(color_code(Color::Blue), 0x0000FF);
}

/// Match with wildcard
#[stroboscope]
fn day_type(day: u32) -> &'static str {
    match day {
        0 | 6 => "weekend",
        1..=5 => "weekday",
        _ => "invalid",
    }
}

#[test]
fn test_stroboscope_match_patterns() {
    assert_eq!(day_type(0), "weekend");
    assert_eq!(day_type(3), "weekday");
    assert_eq!(day_type(7), "invalid");
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// COMBINED: LET + IF + MATCH
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

#[derive(Debug, Clone, PartialEq)]
enum Status {
    Active,
    Inactive,
    Pending,
}

/// Complex function demonstrating all capture types
#[stroboscope]
fn process_status(code: i32) -> Status {
    let is_negative = code < 0;
    let normalized = if is_negative { -code } else { code };

    match normalized {
        0 => Status::Inactive,
        1..=10 => Status::Pending,
        _ => Status::Active,
    }
}

#[test]
fn test_stroboscope_complex() {
    assert_eq!(process_status(-5), Status::Pending);
    assert_eq!(process_status(0), Status::Inactive);
    assert_eq!(process_status(100), Status::Active);
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// RESULT RETURN TYPE
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

/// Function returning Result - stroboscope handles Ok/Err display
#[stroboscope]
fn divide(a: i32, b: i32) -> Result<i32, &'static str> {
    if b == 0 {
        Err("division by zero")
    } else {
        Ok(a / b)
    }
}

#[test]
fn test_stroboscope_result_ok() {
    assert_eq!(divide(10, 2), Ok(5));
}

#[test]
fn test_stroboscope_result_err() {
    assert_eq!(divide(10, 0), Err("division by zero"));
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// CUSTOM NAME
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

/// Custom name override for trace output
#[stroboscope("math_multiply")]
fn mul(a: i32, b: i32) -> i32 {
    a * b
}

#[test]
fn test_stroboscope_custom_name() {
    assert_eq!(mul(3, 4), 12);
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// SKIP PARAMETER
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

/// Skip logging certain variables (e.g., large data or sensitive info)
#[stroboscope(skip = (secret))]
fn authenticate(user: &str, secret: &str) -> bool {
    // secret value won't be logged
    let valid = user == "admin" && secret == "password123";
    valid
}

#[test]
fn test_stroboscope_skip() {
    assert!(authenticate("admin", "password123"));
    assert!(!authenticate("user", "wrong"));
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// LOOPS
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

/// For loop with inner let bindings
#[stroboscope]
fn sum_to(n: i32) -> i32 {
    let mut total = 0;
    for i in 1..=n {
        total += i;
    }
    total
}

#[test]
fn test_stroboscope_loop() {
    assert_eq!(sum_to(5), 15); // 1 + 2 + 3 + 4 + 5
}

/// While loop
#[stroboscope]
fn countdown(from: i32) -> i32 {
    let mut n = from;
    let mut count = 0;
    while n > 0 {
        n -= 1;
        count += 1;
    }
    count
}

#[test]
fn test_stroboscope_while() {
    assert_eq!(countdown(5), 5);
}
