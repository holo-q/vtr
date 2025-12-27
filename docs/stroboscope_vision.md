# The Stroboscope: Total Execution Reconstruction for LLM Agents

> "The trace becomes the code. The code becomes the trace."

## The Revelation

Rust proc macros have **full AST access**. They see:
- Every expression tree (`x + y`, `foo.bar()`, `if cond { a } else { b }`)
- Every variable binding with names and (explicit) types
- Every control flow structure (if/match/loop/for/while)
- Every function signature with parameters and return types
- Every literal value written in source

This means a sufficiently instrumented trace could, in principle, **reconstruct
the original source code** (minus comments and formatting) from the trace alone.

## The Stroboscope Debugger

For LLM agents debugging code, this is transformative. Instead of:
- Reading static source + reading runtime logs + mentally correlating them

The agent receives:
- **A unified stream** where code structure and runtime values are interleaved

```
ENTER calculate(x: i32 = 5, y: i32 = 3) -> i32
  AST  │ let sum = x + y
  EVAL │   x + y = 8
  BIND │   sum ← 8
  AST  │ if sum > 100
  EVAL │   sum > 100 = false
  BRANCH │ taking else
  AST  │ sum
  EVAL │ = 8
EXIT calculate → 8
```

The LLM can **see the code executing**, not just read about it after the fact.

## What Proc Macros CAN Capture

### Structure (Compile-Time, from AST)

| Element | Available | How |
|---------|-----------|-----|
| Function signatures | ✓ | ItemFn contains full sig |
| Parameter names & types | ✓ | FnArg in signature |
| Return type | ✓ | ReturnType in signature |
| Let bindings | ✓ | Local statements |
| Variable names | ✓ | Pat in bindings |
| Explicit type annotations | ✓ | Type in bindings |
| Expression trees | ✓ | Expr variants |
| Control flow (if/match/loop) | ✓ | ExprIf, ExprMatch, etc. |
| Literals in source | ✓ | Lit variants |
| Macro invocations | partial | See post-expansion |
| Function calls | ✓ | ExprCall, ExprMethodCall |
| Struct/enum definitions | ✓ | ItemStruct, ItemEnum |
| Impl blocks | ✓ | ItemImpl |

### Runtime (Captured via Instrumentation)

| Element | Available | How |
|---------|-----------|-----|
| Parameter values | ✓ | Log on entry |
| Return values | ✓ | Log on exit |
| Intermediate values | ✓ | Instrument expressions |
| Branch decisions | ✓ | Log condition result |
| Loop iterations | ✓ | Count and log |
| Timing | ✓ | Instrument entry/exit |
| Stack depth | ✓ | Count spans |
| Error propagation | ✓ | Catch ? operator |

## What Proc Macros CANNOT Capture

### Hard Limitations

| Element | Why Unavailable |
|---------|-----------------|
| **Comments** | Stripped by parser before proc macros run |
| **Formatting/whitespace** | AST is abstract, not concrete syntax |
| **Inferred types** | Only rustc knows; would need compiler plugin |
| **Unexpanded macros** | You see expansion, not original invocation |
| **Cross-crate internals** | Only your annotated items visible |
| **Dead code values** | Branches not taken don't execute |
| **Generic monomorphizations** | AST is template; runtime shows instantiations |

### Recoverable with Extra Work

| Element | How to Recover |
|---------|----------------|
| Inferred types | rust-analyzer integration or type_name::<T>() at runtime |
| Original macros | Heuristics based on expansion patterns |
| Generic instantiations | Log TypeId or type_name at runtime |

## Reconstruction Fidelity Levels

### Level 1: Semantic Equivalence
Reconstruct code that **does the same thing** but may look different:
```rust
// Original
let x = a + b * c;

// Reconstructed (associativity lost)
let x = a + (b * c);  // Or even: let x = (b * c) + a;
```

### Level 2: Structural Fidelity
Reconstruct code with **same structure** but canonical formatting:
```rust
// Original
fn foo(){let x=1;if x>0{x}else{0}}

// Reconstructed
fn foo() -> i32 {
    let x = 1;
    if x > 0 { x } else { 0 }
}
```

### Level 3: Complete Reconstruction
Would require:
- Compiler integration for inferred types
- Comment preservation (not possible)
- Formatting preservation (not possible)

**Level 2 is the practical ceiling for proc macros alone.**

## Trace Format for Reconstruction

### Compact Binary Format
```
[EVENT_TYPE:1][DEPTH:1][TIMESTAMP:8][CORRELATION:8][PAYLOAD:var]

EVENT_TYPE:
  0x01 ENTER_FN     payload: fn_name, params[(name, type, value_ref)]
  0x02 EXIT_FN      payload: return_value_ref
  0x03 LET_BIND     payload: var_name, type?, value_ref
  0x04 EXPR_EVAL    payload: ast_hash, value_ref
  0x05 BRANCH       payload: condition_ast_hash, result, taken_branch
  0x06 LOOP_ITER    payload: loop_id, iteration
  0x07 ERROR        payload: error_ref
  0x08 AST_FRAGMENT payload: ast_hash, ast_json
```

### AST Deduplication
Same expressions in different locations share AST hashes:
```
AST_FRAGMENT[hash=0x1234]: "x + y"
EXPR_EVAL[ast=0x1234, value=8]  // First occurrence
EXPR_EVAL[ast=0x1234, value=15] // Second occurrence, same expression
```

### Value Interning
Large values stored once, referenced by ID:
```
VALUE[id=42]: { "name": "example", "items": [...1000 items...] }
LET_BIND[var="config", value_ref=42]
```

## The Three-Tier Attribute System

Instrumentation should be **opt-in at the granularity you need**:

### Tier 1: Lightweight (Production-Safe)
```rust
#[vtr::on_checkpoint("request_start")]
#[vtr::on_boundary("database")]
#[vtr::instrument]  // entry/exit only
fn handle_request() { ... }
```
- Entry/exit with timing
- Named checkpoints
- Boundary crossings
- Minimal overhead (~microseconds)

Note: Attributes use `on_` prefix to avoid conflicts with declarative macros:
- `#[vtr::on_checkpoint("name")]` vs `checkpoint!("name")`
- `#[vtr::on_boundary("sys")]` vs `boundary!("sys", "op")`
- `#[vtr::on_effect("kind")]` vs `effect!("kind", "op")`

### Tier 2: Structural (Debug Builds)
```rust
#[vtr::branches]      // log control flow decisions
#[vtr::state_machine("conn", field = "self.state")]
#[vtr::trace_errors]  // log on Result::Err
```
- Branch decisions logged
- State transitions detected
- Error paths captured
- Moderate overhead (~10x normal)

### Tier 3: Total Recall (Stroboscope Mode)
```rust
#[vtr::stroboscope]  // EVERYTHING
fn calculate(x: i32, y: i32) -> i32 {
    // Every expression, every binding, every branch
    // Full AST + runtime values
}
```
- Complete execution trace
- Reconstructible source
- Massive overhead (100x+)
- Development/debugging only

## Use Cases

### 1. AI Debugging Agent
The LLM receives the stroboscope trace instead of separate source + logs:
```
ENTER handle_request(req: Request = {method: GET, path: "/api/users"})
  AST  │ let user_id = req.path.split('/').last()
  EVAL │   req.path.split('/') = ["", "api", "users"]
  EVAL │   .last() = Some("users")
  BIND │   user_id ← Some("users")
  AST  │ let user_id = user_id?.parse::<i32>()?
  EVAL │   user_id? = "users"
  EVAL │   .parse::<i32>() = Err(ParseIntError)
  ERROR│   propagating Err(ParseIntError)
EXIT handle_request → Err(ParseIntError)
```

The bug is **visible in the trace**: `"users"` isn't a number.

### 2. Test Corpus Generation
Stroboscope traces become training data:
- Input: source code
- Output: execution trace
- Pairs: (code, trace) for learning code understanding

### 3. Audit & Compliance
Prove exactly what code ran and what it did:
- Reconstructible from trace alone
- Cryptographic hashing of AST fragments
- Tamper-evident execution records

### 4. Time-Travel Debugging
The trace IS a recording:
- Seek to any point in execution
- Inspect values at that moment
- No need to reproduce the bug

## Implementation Roadmap

### Phase 1: Tier 1 Attributes ✅ IMPLEMENTED
- `#[vtr::on_checkpoint("name")]` - emit checkpoint on function entry
- `#[vtr::on_boundary("system")]` - emit boundary on function entry
- `#[vtr::on_effect("kind")]` - emit effect on function entry
- `#[vtr::instrument]` - entry/exit with timing
- `#[vtr::trace_errors]` - emit trace_error on Result::Err return

### Phase 2: Tier 2 Attributes ✅ IMPLEMENTED
- `#[vtr::branches]` ✅ - inject decision!() at every if/match branch
- `#[vtr::state_machine("name", observe = "field")]` ✅ - emit state!() on field changes
- `#[vtr::async_lifecycle]` ✅ - track async spawn/complete with duration
- `#[vtr::resource("name")]` ✅ - track resource acquire/release with duration

### Phase 3: Tier 3 Stroboscope ✅ IMPLEMENTED (core)
**Feature-gated**: Requires `vtr = { features = ["stroboscope"] }` (EXPENSIVE - dev/debug only)

- `#[vtr::stroboscope]` ✅ - total execution capture:
  - Function entry with parameter names, types, and values
  - Every let binding with variable name and bound value
  - Every if condition: actual boolean result + branch taken (then/else)
  - Every match: which arm pattern matched
  - Function exit with return value and duration
  - Recursive: handles nested blocks, loops, closures, async blocks
  - `skip = (var)`: exclude specific variables from logging

**Not yet implemented** (future work):
- AST serialization and hashing for deduplication
- Value interning for large values
- Binary trace format

### Phase 4: Reconstruction Tools
- `vtr-replay`: Step through traces
- `vtr-reconstruct`: Generate source from trace
- `vtr-diff`: Compare traces
- IDE integration: Trace overlay on source

## The Vision

```
┌─────────────────────────────────────────────────────────────────┐
│                    THE STROBOSCOPE STACK                         │
├─────────────────────────────────────────────────────────────────┤
│                                                                  │
│   Source Code                     Trace                          │
│   ┌─────────────┐                ┌─────────────┐                │
│   │fn foo() {   │  ──compile──►  │ AST hashes  │                │
│   │  let x = 1; │                │ + structure │                │
│   │  if x > 0   │                └──────┬──────┘                │
│   │    { x }    │                       │                        │
│   │  else { 0 } │                       ▼                        │
│   └─────────────┘                ┌─────────────┐                │
│         │                        │ Runtime     │                │
│         │ ──execute──►           │ values +    │                │
│         │                        │ decisions   │                │
│         │                        └──────┬──────┘                │
│         │                               │                        │
│         │                               ▼                        │
│         │                        ┌─────────────┐                │
│         │ ◄──reconstruct──       │ Unified     │                │
│         │    (Level 2)           │ Trace       │                │
│                                  │ Stream      │                │
│                                  └─────────────┘                │
│                                         │                        │
│                                         ▼                        │
│                                  ┌─────────────┐                │
│                                  │ LLM Agent   │                │
│                                  │ Debugger    │                │
│                                  └─────────────┘                │
│                                                                  │
└─────────────────────────────────────────────────────────────────┘
```

The stroboscope isn't just a debugger. It's a **bridge between static code and
dynamic execution** that makes both simultaneously visible to AI agents.

---

*"The trace is not a log of what happened. The trace IS the execution,
frozen in time, waiting to be understood."*
