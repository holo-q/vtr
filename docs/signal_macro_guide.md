# signal! Macro Quick Reference

## Overview

The `signal!` macro provides a declarative syntax for emitting VTR signals during tests. It creates a `ScalarSignal` and emits it to the thread-local `VtrContext`.

## Basic Usage

```rust
use vtr::harness::with_context;

let (result, context) = with_context(|| {
    vtr::signal!("metric_name", value, target: target_value, direction);
});

// Access collected signals
for signal in &context.signals {
    println!("{}: {} (target: {})", signal.name, signal.value, signal.target);
}
```

## Syntax Variants

### 1. Minimize (lower is better)

Use for metrics where smaller values are better (latency, memory usage, errors).

```rust
vtr::signal!("latency_ms", 85.0, target: 100.0, minimize);
vtr::signal!("memory_mb", 512.0, target: 1024.0, minimize);
vtr::signal!("error_rate", 0.01, target: 0.05, minimize);
```

**Normalization**: `target / value` (clamped to 0..1)
- `value = 50, target = 100` → normalized = 1.0 (exceeds target)
- `value = 100, target = 100` → normalized = 1.0 (meets target)
- `value = 200, target = 100` → normalized = 0.5 (below target)

### 2. Maximize (higher is better)

Use for metrics where larger values are better (coverage, throughput, accuracy).

```rust
vtr::signal!("coverage", 0.92, target: 0.95, maximize);
vtr::signal!("throughput_rps", 1200.0, target: 1000.0, maximize);
vtr::signal!("accuracy", 0.98, target: 0.95, maximize);
```

**Normalization**: `value / target` (clamped to 0..1)
- `value = 90, target = 80` → normalized = 1.0 (exceeds target)
- `value = 80, target = 80` → normalized = 1.0 (meets target)
- `value = 40, target = 80` → normalized = 0.5 (below target)

### 3. Target (specific value is best)

Use for metrics where a specific value is optimal (not just higher or lower).

```rust
vtr::signal!("precision", 0.95, target: 1.0);
vtr::signal!("timing_ms", 16.7, target: 16.0);  // 60 FPS
```

**Normalization**: Distance from target with 10% tolerance
- Within 10% of target → 1.0
- Beyond tolerance → exponential decay

### 4. With Range (documentation/future use)

Explicitly specify expected range bounds.

```rust
// Note: Use tuple syntax (min, max) not min..max
vtr::signal!("coverage", 0.85, range: (0.0, 1.0), target: 0.95, maximize);
vtr::signal!("score", 42.0, range: (0.0, 100.0), target: 80.0, maximize);
```

**Note**: Range bounds are currently documentation-only. Normalization still uses value/target ratio.

## Expression Support

All arguments can be expressions (not just literals):

```rust
let measured_latency = measure_latency();
let target_latency = config.max_latency;

vtr::signal!("latency", measured_latency, target: target_latency, minimize);

// Complex expressions
vtr::signal!(
    format!("latency_p{}", percentile),
    stats.percentile(percentile),
    target: config.targets[percentile],
    minimize
);
```

## Multiple Signals

Emit multiple signals in one test:

```rust
let (_, context) = with_context(|| {
    vtr::signal!("latency_p50", 85.0, target: 100.0, minimize);
    vtr::signal!("latency_p99", 120.0, target: 150.0, minimize);
    vtr::signal!("coverage", 0.92, target: 0.95, maximize);
    vtr::signal!("accuracy", 0.98, target: 0.95, maximize);
});

assert_eq!(context.signals.len(), 4);
```

## Integration with #[vtr::test]

The macro is designed to work with the `#[vtr::test]` attribute:

```rust
#[vtr::test]
fn performance_benchmark() -> Result<()> {
    let start = Instant::now();

    // ... test code ...

    let elapsed = start.elapsed().as_millis() as f64;
    vtr::signal!("duration_ms", elapsed, target: 1000.0, minimize);

    Ok(())
}
```

## Context Requirements

### Active Context Required

The macro requires an active `VtrContext`:

```rust
// ✅ Good - context active
let (_, context) = with_context(|| {
    vtr::signal!("test", 1.0, target: 2.0, minimize);
});

// ✅ Good - #[vtr::test] establishes context
#[vtr::test]
fn my_test() {
    vtr::signal!("test", 1.0, target: 2.0, minimize);
}

// ⚠️  Silent no-op - no context active
vtr::signal!("test", 1.0, target: 2.0, minimize);  // Signal ignored
```

### No Panic on Missing Context

If no context is active, the signal is silently ignored (not an error). This allows:
- Using signal! in library code that might be called outside tests
- Gradual migration to VTR without breaking existing code
- Conditional signal emission

## Common Patterns

### Performance Testing

```rust
vtr::signal!("latency_mean", stats.mean, target: 100.0, minimize);
vtr::signal!("latency_p50", stats.p50, target: 100.0, minimize);
vtr::signal!("latency_p95", stats.p95, target: 150.0, minimize);
vtr::signal!("latency_p99", stats.p99, target: 200.0, minimize);
vtr::signal!("throughput_rps", stats.rps, target: 1000.0, maximize);
```

### Coverage Metrics

```rust
vtr::signal!("line_coverage", coverage.lines, target: 0.95, maximize);
vtr::signal!("branch_coverage", coverage.branches, target: 0.90, maximize);
vtr::signal!("function_coverage", coverage.functions, target: 0.95, maximize);
```

### Resource Usage

```rust
vtr::signal!("memory_peak_mb", monitor.peak_mb(), target: 512.0, minimize);
vtr::signal!("cpu_avg_percent", monitor.avg_cpu(), target: 50.0, minimize);
vtr::signal!("disk_io_mb", monitor.disk_io(), target: 100.0, minimize);
```

### Quality Metrics

```rust
vtr::signal!("test_count", suite.count(), target: 100.0, maximize);
vtr::signal!("assertion_count", suite.assertions(), target: 500.0, maximize);
vtr::signal!("mutation_score", mutation.score(), target: 0.80, maximize);
```

## Macro Expansion

Understanding what the macro does:

```rust
// This:
vtr::signal!("latency", 85.0, target: 100.0, minimize);

// Expands to:
vtr::harness::emit_signal(
    vtr::ScalarSignal::minimize("latency", 85.0, 100.0)
);

// Which calls:
VTR_CONTEXT.with(|ctx| {
    if let Some(context) = ctx.borrow_mut().as_mut() {
        context.add_signal(Box::new(signal));
    }
});
```

## Limitations

1. **Range is documentation-only**: The `range:` parameter is currently stored but not used in normalization
2. **Scalar signals only**: The macro currently only supports `ScalarSignal`, not vector or gradient signals
3. **Tuple range syntax**: Must use `(min, max)` not `min..max` due to macro parsing limitations

## Future Extensions

Potential enhancements:

- Vector signal support: `vtr::vector_signal!("multi", dimensions: [...]);`
- Gradient signal support: `vtr::gradient_signal!("opt", gradient: -5.0);`
- Unit support: `vtr::signal!("latency", 85.0, target: 100.0, minimize, unit: "ms");`
- Weight support: `vtr::signal!("coverage", 0.92, target: 0.95, maximize, weight: 2.0);`

## Troubleshooting

### Signal not appearing in context

Check that:
1. Context is active (`with_context()` or `#[vtr::test]`)
2. Signal is emitted inside the closure/test function
3. Context is examined after the closure completes

### Type errors

Ensure:
1. Value and target are `f64` (use `.as_f64()` or `as f64` cast if needed)
2. Direction is one of: `minimize`, `maximize`, or omitted
3. Range uses tuple syntax `(min, max)` not `min..max`

### Compilation errors

Common issues:
1. Missing `use vtr::signal;` (macro is `#[macro_export]` so available at crate root)
2. Direction typo (must be exactly `minimize` or `maximize`)
3. Missing `target:` keyword

## Related Documentation

- [VTR Architecture](../CLAUDE.md) - Overall VTR design
- [ScalarSignal API](../src/signals/scalar.rs) - Signal implementation
- [Test Harness](../src/harness/README.md) - Context and test infrastructure
