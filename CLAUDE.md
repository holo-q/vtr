# VTR: Verifier-Trace-Reward Orchestration Protocol

VTR is **THE tracing library for AI-assisted development**. It transforms execution
traces from passive logs into active debugging companions that guide agents toward
correct behavior.

VTR is a multi-dimensional testing framework designed for AI-assisted development.
Instead of binary pass/fail, tests produce continuous metrics, traces, and contextual
prompts that guide improvement toward perfection.

**Key differentiators:**
- **Async-safe depth tracking** via span ancestry (not thread-local)
- **Semantic categories** (state/decision/effect/boundary) not just severity levels
- **Ring buffer capture** for zero-cost tracing until failure
- **Correlation IDs** for tracking operations across async boundaries
- **Continuous reward signals** for gradient-based optimization

## Philosophy: Tests as Reward Signals

Traditional testing is binary: pass or fail. This works for humans who understand
nuance, but AI agents benefit from richer signals:

- **Scalar rewards**: How close to perfect? (0.0 = broken, 1.0 = ideal)
- **Vector rewards**: Multiple dimensions (coverage, performance, readability)
- **Gradient rewards**: Direction of improvement (what to optimize)
- **Contextual prompts**: What to try next based on current state

VTR treats tests as **reward functions** that guide AI toward better solutions.

### The "Never Done" Principle

Even when all tests pass (reward = 1.0), VTR suggests improvements:
- Coverage gaps at 95%+ coverage
- Mutation testing to verify test quality
- Adversarial inputs to find edge cases
- Meta-review triggers for architectural changes

Passing tests are the beginning, not the end.

## Architecture Overview

```
VTR Orchestration
├── Core Protocol (traits & abstractions)
│   ├── Verifier: runs tests, produces scores
│   ├── Tracer: captures execution events
│   ├── RewardVector: multi-dimensional scoring
│   ├── Prompter: generates contextual guidance
│   └── Orchestrator: coordinates the pipeline
│
├── Signal Types (multi-dimensional rewards)
│   ├── BinarySignal: pass/fail (0.0 or 1.0)
│   ├── ScalarSignal: continuous metric (normalized 0.0..1.0)
│   ├── VectorSignal: multiple dimensions
│   └── GradientSignal: direction + magnitude
│
├── Prompt System (contextual guidance)
│   ├── MetaTrigger: when to request meta-review
│   ├── TriggerContext: aggregated test state
│   ├── PromptTemplate: structured prompt generation
│   └── MetaReviewPrompter: orchestrates meta-review
│
├── Recurrence Patterns ("never done")
│   ├── NeverDone: improvement suggestions even when passing
│   ├── CoverageAnalyzer: identifies coverage gaps
│   ├── MutationHint: suggests mutation testing
│   └── AdversarialGenerator: generates edge cases
│
├── Collector & Output (ergonomic API)
│   ├── TestResult: individual test outcome
│   ├── TestCollector: builder for test suites
│   ├── TestResults: aggregated results
│   └── Output formatters: human-readable summaries
│
├── Test Harness (#[vtr::test] framework)
│   ├── VtrTestCase: inventory-registered test metadata
│   ├── VtrTestResult: per-test outcome with signals
│   ├── VtrContext: thread-local signal collector
│   ├── VtrReport: aggregated report generation
│   ├── signal!: declarative signal emission macro
│   └── run_test: wrapper for test execution
│
├── Tracing (first-class execution traces)
│   ├── TraceKind: semantic event categories
│   ├── VtrLayer: tracing-subscriber layer
│   ├── VtrFormat: custom formatter with depth
│   ├── RingBuffer: adaptive trace storage
│   ├── Semantic macros: state!, decision!, etc.
│   ├── JournaldLayer: journald sink with level prefix
│   ├── CompactingJournaldLayer: consolidates duplicates
│   └── BufferedLayer: TUI log deferral
│
├── Logging (centralized logging infrastructure)
│   ├── LoggingConfig: paths and component name
│   ├── LoggingArgs: CLI --debug flag
│   ├── init(): standard journald + stderr
│   ├── init_compacting(): with duplicate consolidation
│   ├── init_tui(): buffered for TUI apps
│   └── SIGHUP hot-reload: level changes without restart
│
└── X11 Domain (feature-gated)
    ├── XSession: Xvfb/Xephyr orchestration
    ├── Input: XTEST keyboard/mouse simulation
    ├── Ewmh: window manager interactions
    ├── TestWindowBuilder: create test windows
    ├── TestProcess: managed child processes
    ├── Sandbox: isolated environment setup
    └── Frame: window frame geometry
```

## Core Traits and Types

### Verifier

The `Verifier` trait defines test execution:

```rust
pub trait Verifier {
    fn verify(&self) -> VerifyResult;
}

pub struct VerifyResult {
    pub passed: bool,
    pub signals: Vec<Box<dyn RewardSignal>>,
    pub trace: Vec<TraceEvent>,
    pub hints: Vec<ImprovementHint>,
}
```

Verifiers produce:
- Binary result (passed/failed)
- Multi-dimensional signals (performance, coverage, etc.)
- Execution trace for debugging
- Improvement hints for next iteration

### Tracer

The `Tracer` trait captures execution events:

```rust
pub trait Tracer {
    fn record(&mut self, event: TraceEvent);
    fn flush(&mut self) -> Vec<TraceEvent>;
}

pub struct TraceEvent {
    pub timestamp: u64,
    pub category: String,
    pub message: String,
    pub metadata: HashMap<String, String>,
}
```

Traces provide:
- Chronological execution history
- Categorized events (setup, action, verify, teardown)
- Metadata for correlation and debugging
- Foundation for replay and analysis

---

## Tracing: The T in VTR

> "Program traces are your elevator to heaven. No trace, no elevator."

Tracing is a first-class citizen in VTR. Not logging - **tracing**. The distinction matters.

### Logs vs Traces

```
Logs:   "connection failed"
Trace:  src/x11/session.rs:247 XSession::connect → "connection failed"
```

**Logs** are messages floating in the void. **Traces** are messages situated in code structure.
The location chain `module:function:file:line` transforms noise into signal.

Without location, you're reading tea leaves. With location, you can follow the execution
through the circuit and find exactly where things diverged from expectation.

### The Discipline

> **Every decision point traces. Every state change traces. Every boundary crossing traces.**

The code should read like a story when you read its trace. If you can't follow the trace,
you can't debug the code. This isn't about adding more logs - it's about strategic
instrumentation at every point where the program makes a choice or changes state.

### Depth Markers: The Call Tree Unfolding

VTR traces show execution depth visually:

```
10:30:00.123 → XSession::connect display=":99"
10:30:00.124   → find_display_number
10:30:00.125     → check_lock_file path="/tmp/.X99-lock"
10:30:00.126     ← check_lock_file exists=true
10:30:00.127   ← find_display_number result=99
10:30:00.128   → open_connection
10:30:00.129     → RustConnection::connect
10:30:00.200       ✗ error: "Connection refused"
10:30:00.200     ← RustConnection::connect err="Connection refused"
10:30:00.201   ← open_connection err="Connection refused"
10:30:00.202 ← XSession::connect err="Connection refused"
```

The arrows show entry (→) and exit (←). Indentation shows depth. You can **see** the
stack unwinding. The error bubbles up visibly through the call chain.

**Implementation:**

```rust
#[vtr::trace]  // Wraps function with entry/exit tracing
fn connect(&mut self) -> Result<()> {
    // Entry: push depth, emit "→ connect"
    let result = self.inner_connect()?;
    // Exit: emit "← connect", pop depth
    result
}
```

**Depth Tree Characters:**
```
→     enter (top level)
│→    enter (nested, parent still open)
││→   enter (deeper)
││←   exit (success)
││←✗  exit (error)
│←    exit
←     exit
```

The tree structure is rendered dim/gray so it provides structure without distraction.
Your eye naturally flows to the colored semantic markers and messages.

### Semantic Categories

> **Status:** ✅ Implemented - `src/trace/macros.rs`

VTR uses semantic categories, not just severity levels. Categories describe *what kind*
of event occurred, not just how important it is:

| Category | Symbol | Color | Meaning |
|----------|--------|-------|---------|
| `boundary` | (none) | magenta | Crossing module/system boundary |
| `state` | ◆ | yellow | State machine transition |
| `decision` | ? | blue | Branch point taken |
| `effect` | ! | red | Side effect (I/O, mutation) |
| `checkpoint` | ● | green | Milestone reached |
| `error` | ✗ | red bold | Error occurred |

**Usage:**

```rust
vtr::state!("connection", Disconnected -> Connecting);
vtr::decision!(retry_count < max_retries, "retry" | "abort");
vtr::boundary!("x11", "open_display");
vtr::effect!("file", "write", path = "/tmp/x");
vtr::checkpoint!("initialization complete");
```

**Output:**

```
10:30:00 → connect
10:30:00   ◆ state: Disconnected → Connecting
10:30:00   ┃ boundary: x11::open_display
10:30:00     ? decision: retry=true reason="transient"
10:30:00     ● checkpoint: display_ready
10:30:00   ◆ state: Connecting → Connected
10:30:00 ← connect
```

### Visual Language

Every trace element has meaning. Color IS meaning.

```
┌─────────────────────────────────────────────────────────────────────────┐
│  DEPTH      CATEGORY    LOCATION              MESSAGE                    │
├─────────────────────────────────────────────────────────────────────────┤
│  →          boundary    session.rs:47        XSession::connect          │
│  │          (magenta)   (dim)                display=":99"              │
│  │                                           (cyan)  (green)            │
│  │→         state       session.rs:52        ◆ Disconnected → Connecting│
│  ││         (yellow)                           (white)     → (cyan)     │
│  ││→        decision    session.rs:58        ? retry=true               │
│  │││        (blue)                             (yellow bool)            │
│  │││→       effect      io.rs:23             ! write path="/tmp/x"      │
│  ││││       (red)                              (magenta path)           │
│  │││←       effect                           ! write ok                 │
│  ││←        decision                         → chose: retry             │
│  │←         state                            ◆ Connecting → Connected   │
│  ←          boundary                         XSession::connect ok       │
└─────────────────────────────────────────────────────────────────────────┘
```

**Field Syntax Highlighting:**
- Field names: cyan (`display=`)
- String values: green (`":99"`)
- Numeric values: yellow (`42`)
- Paths: magenta (`/tmp/x`)
- Booleans: green (true) / red (false)
- Errors: red bold

### Trace Scopes

> **Status:** Vision - not yet implemented

Group related events into named regions:

```rust
vtr::scope!("authentication", {
    vtr::trace!("checking credentials");
    let result = auth.verify(creds)?;
    vtr::trace!("credentials valid");
});
```

**Output:**

```
10:30:00 ┌─ authentication ──────────────────────────┐
10:30:00 │  checking credentials                     │
10:30:01 │  credentials valid                        │
10:30:01 └─ authentication (1.2s) ───────────────────┘
```

Scopes provide:
- Visual grouping of related events
- Timing (how long the scope took)
- Collapsibility (hide scope internals in summaries)
- Named regions for querying

### Causality Chains

> **Status:** Vision - not yet implemented

Link events that caused other events:

```rust
let cause = vtr::event!("user_click", x = 100, y = 200);
// ... later ...
vtr::event!("window_focus", wid = 0x4000001).caused_by(&cause);
```

**Output:**

```
10:30:00 [ev-001] user_click x=100 y=200
10:30:01 [ev-002] window_focus wid=0x4000001 ← caused_by=[ev-001]
```

When something fails, you can trace backwards through the causality chain to find
the root cause.

### Adaptive Verbosity

> **Status:** ✅ Implemented - `src/trace/buffer.rs` (RingBuffer)

The dream: trace everything, pay for nothing (until you need it).

**Ring Buffer Approach:**

```
┌─────────────────────────────────────────────────┐
│              Ring Buffer (last 10K events)       │
│  ┌───┬───┬───┬───┬───┬───┬───┬───┬───┬───┐     │
│  │ ● │ ● │ ● │ ● │ ● │ ● │ ● │ ● │ ● │ ● │ ←──  │
│  └───┴───┴───┴───┴───┴───┴───┴───┴───┴───┘     │
│        ↓                                         │
│   On success: discard                            │
│   On failure: DUMP → prompt                      │
└─────────────────────────────────────────────────┘
```

Always tracing at full verbosity into an in-memory ring buffer. Zero disk I/O during
normal operation. On failure, the last N events materialize. You get the full context
leading up to the error without paying the cost when things work.

```rust
pub struct AdaptiveTracer {
    buffer: RingBuffer<TraceEvent>,
    capacity: usize,
}

impl AdaptiveTracer {
    /// On error, materialize the ring buffer contents
    pub fn dump_on_error(&self) -> Vec<TraceEvent> {
        self.buffer.drain()
    }
}
```

**Level Escalation (alternative):**

```
Normal:  INFO ─────────────────────●─────────────────→
                                   │ error detected
                                   ▼
Escalated:                    DEBUG ════════════════→
```

Miss the "before" but capture the "after". Good for understanding what happened
next, but the ring buffer approach is more powerful for root cause analysis.

### Trace Compression

> **Status:** Vision - not yet implemented

Reduce noise without losing information.

**Loop Compression:**

```
// Instead of:
10:30:00 → retry attempt=1
10:30:00 ← retry failed
10:30:01 → retry attempt=2
10:30:01 ← retry failed
10:30:02 → retry attempt=3
10:30:02 ← retry failed

// Show:
10:30:00 ↻ retry ×3 (all failed) [2s total]
```

**Stable State Elision:**

```
// Instead of:
10:30:00 ● heartbeat ok
10:30:01 ● heartbeat ok
... (100 more)

// Show:
10:30:00 ● heartbeat ok (×104, stable for 103s)
```

**Pattern Collapse:**

```
// Instead of every iteration:
→ process_item id=1
← process_item
→ process_item id=2
...

// Show:
→ process_item ×1000 (ids 1..1000) [avg 2.3ms each]
```

### Trace Queries

> **Status:** Vision - CLI not yet implemented. Programmatic queries via RingBuffer available.

The trace is data. Query it.

```bash
# Only state transitions
vtr trace --category=state

# Top-level calls only
vtr trace --depth=1

# Everything after first error
vtr trace --since-first=error

# Context window around event
vtr trace --around=ev-42 --window=10

# Slowest functions
vtr trace --slow=10

# Path through specific module
vtr trace --through=x11::session
```

**Programmatic queries:**

```rust
let trace = vtr::capture(|| {
    run_test();
});

// Query the captured trace
let state_changes = trace.filter(|e| e.category == Category::State);
let slow_calls = trace.filter(|e| e.duration > Duration::from_millis(100));
let error_context = trace.window_around(|e| e.is_error(), 10);
```

### Trace Correlation

> **Status:** Vision - not yet implemented

Track a logical operation across boundaries with correlation IDs:

```rust
let trace_id = vtr::trace_id();  // "tr-a1b2c3"

vtr::with_trace_id(trace_id, || {
    connect()?;      // [tr-a1b2c3] → connect
    authenticate()?; // [tr-a1b2c3] → authenticate
    operate()?;      // [tr-a1b2c3] → operate
});
```

In multi-process or async systems:

```
Process A [tr-a1b2c3]: → send_request
Process B [tr-a1b2c3]: → handle_request    ← same trace_id
Process B [tr-a1b2c3]: ← handle_request
Process A [tr-a1b2c3]: ← send_request
```

Follow a logical operation across process boundaries.

### Trace Budgets

> **Status:** Vision - not yet implemented

Too much tracing is a smell. Enforce limits:

```rust
#[vtr::trace_budget(max_events = 1000, max_depth = 10)]
fn should_be_simple() {
    // If this function produces >1000 trace events
    // or nests >10 deep, something is wrong
}
```

Trace budget violation = test failure. Forces simplicity.

### Trace Profiles

> **Status:** Vision - not yet implemented

Configure tracing behavior for different contexts:

```toml
# ~/Workspace/tracing.toml

[profiles.interactive]
depth = "unlimited"
categories = ["all"]
format = "tree"
color = true

[profiles.ci]
depth = 3
categories = ["state", "error", "boundary", "checkpoint"]
format = "compact"
color = false

[profiles.production]
depth = 1
categories = ["error"]
format = "json"
ring_buffer = 1000
```

```rust
vtr::init_tracing(Profile::from_env());  // VTR_TRACE_PROFILE=ci
```

### Trace Invariants

> **Status:** Vision - not yet implemented

Assert properties about the trace itself:

```rust
#[vtr::trace_invariant]
fn no_concurrent_cpu_scheduling(trace: &Trace) -> bool {
    // No two TaskScheduled events with same cpu within 1ms
    for window in trace.events().windows(2) {
        if let [a, b] = window {
            if a.is("TaskScheduled") && b.is("TaskScheduled")
               && a.field("cpu") == b.field("cpu")
               && (b.timestamp - a.timestamp) < Duration::from_millis(1) {
                return false;
            }
        }
    }
    true
}
```

The trace becomes a verification target. VTR checks properties of the execution
history, not just final state.

### Trace Patterns for Prompt Generation

> **Status:** Vision - not yet implemented

Build a pattern library that generates prompts:

```rust
vtr::trace_pattern! {
    name: "connection_retry_exhaustion",
    pattern: [
        Event("connect", _),
        Event("retry", _),  // 3+ consecutive
        Event("retry", _),
        Event("retry", _),
        Event("error", { kind: "exhausted" }),
    ],
    prompt: r#"
        Connection failed after multiple retries.
        Check:
        1. Is the server actually running?
        2. Is the address correct?
        3. Network/firewall issues?
    "#,
}
```

When this pattern appears in a trace, VTR generates the associated prompt automatically.

### The Prompt Pipeline

When a test fails, VTR captures the trace and generates a debugging prompt:

```
┌─────────────────────────────────────────────────┐
│  Test: test_connection_retry                     │
│  Result: FAILED                                  │
├─────────────────────────────────────────────────┤
│  Trace (last 20 events):                         │
│                                                  │
│  → connect display=":99"                         │
│    ◆ Disconnected → Connecting                   │
│    │→ open_socket                                │
│    │← open_socket ok                             │
│    │→ authenticate                               │
│    │  ? method="MIT-MAGIC-COOKIE-1"              │
│    │  ! read path="/home/user/.Xauthority"       │
│    │  ✗ error: "Permission denied"        ← HERE │
│    │←✗ authenticate err                          │
│    ◆ Connecting → Failed                         │
│  ←✗ connect err="auth failed"                    │
├─────────────────────────────────────────────────┤
│  Analysis:                                       │
│  1. Socket opened successfully                   │
│  2. Auth method: MIT-MAGIC-COOKIE-1              │
│  3. Failed reading .Xauthority (permission)      │
│                                                  │
│  Suggestion: Check read permissions on           │
│  ~/.Xauthority for the test user.                │
└─────────────────────────────────────────────────┘
```

The trace IS the debugging context. AI reads the trace, sees the failure point,
suggests the fix based on the visible execution path.

### Integration with spaceship-std

VTR tracing builds on `spaceship-std` logging infrastructure:

```rust
// spaceship-std provides the foundation
use spaceship_std::init_logging;

// VTR adds semantic tracing on top
use vtr::tracing::{state, decision, boundary, effect, checkpoint};

fn main() {
    // Initialize with spaceship-std (journald + stderr)
    spaceship_std::init_logging!("my-app", &args.logging);

    // Use VTR semantic macros
    state!("app", Init -> Ready);
    checkpoint!("startup complete");
}
```

**Output format (from spaceship-std):**

```
14:30:00.123 DEBUG my_app:connect:session.rs:47 ◆ state: Init → Ready
             │     │      │       │             │
             │     │      │       │             └─ message with semantic marker
             │     │      │       └─ file:line (situates in code)
             │     │      └─ function name from #[instrument]
             │     └─ module path
             └─ timestamp
```

The location chain `module:function:file:line` is always shown. This is VTR's
core principle: traces must be situated in code structure to be useful.

### Tracing Discipline Checklist

When instrumenting code for VTR:

- [ ] Every public function has `#[instrument]` or `#[vtr::trace]`
- [ ] State machine transitions use `vtr::state!()`
- [ ] Branch points use `vtr::decision!()`
- [ ] External calls use `vtr::boundary!()`
- [ ] Side effects use `vtr::effect!()`
- [ ] Milestones use `vtr::checkpoint!()`
- [ ] Error paths include context in the trace
- [ ] Long operations have intermediate progress traces
- [ ] Async boundaries preserve trace correlation IDs

The goal: reading the trace tells the complete story of execution

### RewardVector

Multi-dimensional scoring aggregation:

```rust
pub struct RewardVector {
    signals: Vec<Box<dyn RewardSignal>>,
}

impl RewardVector {
    pub fn aggregate(&self) -> f64 {
        // Weighted average of normalized signals
    }

    pub fn gradients(&self) -> Vec<GradientSignal> {
        // Direction and magnitude for each dimension
    }

    pub fn target_met(&self) -> bool {
        // All signals meet their targets
    }
}
```

Rewards enable:
- Continuous optimization (not just pass/fail)
- Multi-objective balancing (speed vs. memory)
- Gradient-based improvement suggestions
- Partial credit for incomplete solutions

### Prompter

Contextual guidance generation:

```rust
pub trait Prompter {
    fn generate_prompt(&self, context: &PromptContext) -> String;
}

pub struct PromptContext {
    pub results: Vec<VerifyResult>,
    pub history: Vec<VerifyResult>,
    pub metadata: HashMap<String, String>,
}
```

Prompts provide:
- Test-specific guidance ("increase coverage in module X")
- Historical context ("reward decreasing over 3 runs")
- Meta-review triggers ("fundamental design issue detected")
- Next-action suggestions ("try adversarial input Y")

### Orchestrator

Coordinates the full VTR pipeline:

```rust
pub trait Orchestrator {
    fn run(&mut self) -> OrchestratorResult;
}

pub struct OrchestratorResult {
    pub verify_result: VerifyResult,
    pub prompt: Option<String>,
    pub meta_trigger: Option<MetaTrigger>,
    pub actions: Vec<Action>,
}
```

The orchestrator:
1. Runs verifiers
2. Collects signals and traces
3. Generates prompts
4. Checks meta-review triggers
5. Produces recurrence actions

## Signal Types

### BinarySignal

Simple pass/fail (0.0 or 1.0):

```rust
let signal = BinarySignal::new("Connection", true);
assert_eq!(signal.value(), 1.0);
assert_eq!(signal.normalized(), 1.0);
assert!(signal.target_met());
```

Use for: health checks, connection status, compilation success.

### ScalarSignal

Continuous metric with normalization:

```rust
let signal = ScalarSignal::new("Coverage")
    .value(0.85)
    .range(0.0, 1.0)
    .target(0.95)
    .direction(Direction::Maximize);

assert_eq!(signal.value(), 0.85);
assert_eq!(signal.normalized(), 0.85);
assert!(!signal.target_met()); // 0.85 < 0.95
```

Use for: coverage, performance metrics, memory usage.

Normalization strategies:
- `range(min, max)`: linear normalization
- `log_scale(min, max)`: logarithmic normalization
- `custom(fn)`: custom normalization function

### VectorSignal

Multiple dimensions with weights:

```rust
let signal = VectorSignal::new("Quality")
    .dimension("coverage", 0.85, 1.0, Direction::Maximize)
    .dimension("performance", 120.0, 0.8, Direction::Minimize)
    .dimension("readability", 0.90, 1.5, Direction::Maximize);

assert_eq!(signal.aggregate(), 0.85 * 1.0 + 0.8 * 0.8 + 0.9 * 1.5);
```

Use for: multi-objective optimization, composite scores.

Aggregation:
- Weighted sum (default)
- Minimum (worst dimension)
- Product (all dimensions matter)
- Custom aggregation function

### GradientSignal

Direction and magnitude for optimization:

```rust
let signal = GradientSignal::new("Latency")
    .current(120.0)
    .target(100.0)
    .direction(Direction::Minimize)
    .gradient(-20.0); // decrease by 20ms

assert_eq!(signal.magnitude(), 20.0);
assert_eq!(signal.direction(), Direction::Minimize);
```

Use for: optimization loops, gradient descent, RL training.

## Prompt System

### MetaTrigger

Conditions for requesting meta-review from analyst:

```rust
pub enum MetaTrigger {
    /// Multiple failures with same pattern
    RecurringFailure { count: usize, pattern: String },

    /// Reward decreasing over time
    DegradingReward { threshold: f64, history: Vec<f64> },

    /// Coverage stuck despite attempts
    PlateauedCoverage { attempts: usize, coverage: f64 },

    /// Architecture preventing optimization
    FundamentalIssue { reason: String },
}
```

Meta-review triggers:
- Escape local minima (stuck in bad pattern)
- Identify architectural issues (wrong abstraction)
- Suggest fundamental refactoring (not just tuning)
- Request human guidance (ambiguous requirements)

### TriggerContext

Aggregated state for trigger evaluation:

```rust
pub struct TriggerContext {
    pub current: VerifyResult,
    pub history: Vec<VerifyResult>,
    pub attempts: usize,
    pub metadata: HashMap<String, String>,
}

impl TriggerContext {
    pub fn eval(&self, trigger: &MetaTrigger) -> bool {
        // Evaluate trigger condition against context
    }
}
```

Context enables:
- Historical pattern detection
- Trend analysis (improving/degrading)
- Attempt counting (stuck in loop)
- Metadata correlation (external factors)

### PromptTemplate

Structured prompt generation:

```rust
pub struct PromptTemplate {
    sections: Vec<PromptSection>,
}

pub enum PromptSection {
    Summary(String),
    Signals(Vec<Box<dyn RewardSignal>>),
    Trace(Vec<TraceEvent>),
    Hints(Vec<ImprovementHint>),
    MetaReview(MetaTrigger),
}
```

Templates produce:
- Formatted summaries (test results overview)
- Signal breakdowns (per-dimension scores)
- Trace excerpts (relevant events only)
- Actionable hints (concrete next steps)
- Meta-review requests (analyst invocation)

### MetaReviewPrompter

Orchestrates meta-review workflow:

```rust
let prompter = MetaReviewPrompter::new()
    .trigger(MetaTrigger::PlateauedCoverage { attempts: 5, coverage: 0.85 })
    .context(TriggerContext::from_results(&results))
    .template(PromptTemplate::default());

let prompt = prompter.generate();
// Produces: "Coverage stuck at 85% after 5 attempts. Meta-review needed..."
```

Meta-review workflow:
1. Detect trigger condition
2. Gather relevant context
3. Generate structured prompt
4. Invoke analyst (external process)
5. Apply analyst recommendations

## Recurrence Patterns

### NeverDone

Improvement suggestions even when tests pass:

```rust
let never_done = NeverDone::new()
    .coverage_target(0.95)
    .mutation_score_target(0.80)
    .performance_target(100.0, Direction::Minimize);

let result = VerifyResult::default(); // all tests pass
let actions = never_done.generate_actions(&result);

for action in actions {
    match action.kind {
        ActionKind::Prompt => println!("💭 {}", action.message),
        ActionKind::Task => println!("📋 {}", action.message),
        ActionKind::MetaReview => println!("🔍 {}", action.message),
        ActionKind::Commit => println!("✅ {}", action.message),
    }
}
```

NeverDone generates:
- Coverage gap analysis (missing branches)
- Mutation testing hints (weak tests)
- Performance optimization suggestions
- Adversarial input generation
- Meta-review triggers (architectural issues)

### CoverageAnalyzer

Identifies coverage gaps even at high coverage:

```rust
pub struct CoverageGap {
    pub kind: CoverageGapKind,
    pub location: String,
    pub priority: f64,
    pub hint: String,
}

pub enum CoverageGapKind {
    UncoveredBranch,
    UncoveredLine,
    UncoveredFunction,
    ShallowCoverage, // covered but not tested thoroughly
}
```

Coverage analysis:
- Branch coverage (all paths tested)
- Line coverage (all code executed)
- Function coverage (all functions called)
- Shallow coverage detection (executed but not verified)
- Priority ranking (critical gaps first)

### MutationHint

Suggests mutation testing to verify test quality:

```rust
pub struct MutationHint {
    pub strategy: MutationStrategy,
    pub location: String,
    pub rationale: String,
}

pub enum MutationStrategy {
    /// Flip boolean conditions
    BooleanMutation,
    /// Change arithmetic operators
    ArithmeticMutation,
    /// Remove statements
    StatementDeletion,
    /// Replace constants
    ConstantMutation,
}
```

Mutation testing:
- Verify tests actually verify (not just execute)
- Identify weak test assertions
- Suggest specific mutations to try
- Rank mutations by priority

### AdversarialGenerator

Generates edge cases to find bugs:

```rust
pub struct EdgeCase {
    pub kind: EdgeCaseKind,
    pub input: String,
    pub rationale: String,
}

pub enum EdgeCaseKind {
    Boundary,    // min/max values
    Empty,       // empty strings, zero-length arrays
    Large,       // extreme sizes
    Malformed,   // invalid format
    Concurrent,  // race conditions
}
```

Adversarial generation:
- Boundary value analysis
- Empty/null input testing
- Large input stress testing
- Malformed input robustness
- Concurrency race conditions

## X11 Domain (Feature-Gated)

Enable with `features = ["x11"]` in Cargo.toml.

### XSession

Orchestrates Xvfb/Xephyr test environments:

```rust
use vtr::x11::{XSession, XSessionBuilder, Backend};

let session = XSessionBuilder::new()
    .backend(Backend::Xephyr)
    .display(":99")
    .size(1920, 1080)
    .build()?;

session.start()?;
// Run tests against :99
session.stop()?;
```

Session management:
- Xvfb (headless, fast) or Xephyr (nested, visible)
- Automatic display allocation
- Window manager launching (xfwm4, etc.)
- Cleanup on drop (no orphaned X servers)

### Input

XTEST-based keyboard/mouse simulation:

```rust
use vtr::x11::{Input, button};

let input = Input::connect(":99")?;

// Keyboard
input.type_string("hello world")?;
input.key_press("Return")?;
input.key_combo(&["Control", "c"])?;

// Mouse
input.move_to(100, 200)?;
input.click(button::LEFT)?;
input.drag(button::LEFT, 100, 200, 300, 400)?;
```

Input simulation:
- Keyboard: type strings, press keys, combos
- Mouse: move, click, drag, scroll
- Timing: configurable delays between events
- Verification: wait for window state changes

### Ewmh

Extended Window Manager Hints interactions:

```rust
use vtr::x11::Ewmh;

let ewmh = Ewmh::connect(":99")?;

// Window queries
let windows = ewmh.list_windows()?;
let active = ewmh.get_active_window()?;
let name = ewmh.get_window_name(window)?;

// Window actions
ewmh.activate_window(window)?;
ewmh.close_window(window)?;
ewmh.maximize_window(window)?;

// Workspace
let workspace = ewmh.get_current_workspace()?;
ewmh.set_window_workspace(window, 2)?;
```

EWMH support:
- Window enumeration and queries
- Window state manipulation
- Workspace management
- Desktop properties

### TestWindowBuilder

Create test windows with specific properties:

```rust
use vtr::x11::TestWindowBuilder;

let window = TestWindowBuilder::new()
    .title("Test Window")
    .size(640, 480)
    .position(100, 100)
    .visible(true)
    .build()?;

// Window stays alive until dropped
drop(window);
```

Test window features:
- Customizable size, position, title
- Override-redirect (bypass WM)
- Event mask configuration
- Automatic cleanup on drop

### TestProcess

Managed child processes with lifecycle hooks:

```rust
use vtr::x11::{TestProcess, ProcessState};

let process = TestProcess::new("xfce4-panel")
    .env("DISPLAY", ":99")
    .startup_timeout(5000) // 5s
    .shutdown_timeout(2000) // 2s
    .spawn()?;

assert_eq!(process.state(), ProcessState::Running);

process.stop()?; // graceful shutdown
```

Process management:
- Environment setup (DISPLAY, etc.)
- Startup verification (window appeared, etc.)
- Graceful shutdown (SIGTERM, then SIGKILL)
- State tracking (Starting, Running, Stopped, Failed)

### Sandbox

Isolated environment for tests:

```rust
use vtr::x11::{Sandbox, apply_env, restore_env};

let sandbox = Sandbox::new()
    .env("DISPLAY", ":99")
    .env("HOME", "/tmp/test-home")
    .cleanup_on_drop(true);

let _guard = sandbox.activate()?;
// Environment modified
drop(_guard);
// Environment restored
```

Sandbox features:
- Environment isolation (HOME, XDG_*, etc.)
- Filesystem isolation (tmp directories)
- Automatic cleanup on drop
- Nested sandboxes (stack multiple)

### Frame

Window frame geometry and decoration:

```rust
use vtr::x11::{Frame, FrameGeometry, ButtonLayout};

let frame = Frame::new(window)?;

let geometry = frame.geometry()?;
println!("Content: {}x{}", geometry.width, geometry.height);
println!("Frame: {}x{}", geometry.frame_width, geometry.frame_height);
println!("Titlebar: {}px", geometry.titlebar_height);

let layout = frame.button_layout()?;
println!("Left: {:?}", layout.left);
println!("Right: {:?}", layout.right);
```

Frame inspection:
- Content area dimensions
- Frame extents (borders + titlebar)
- Button layout (close, maximize, minimize)
- Position (screen coordinates)

## Test Framework Integration

VTR extends `cargo test` natively via the `#[vtr::test]` attribute. No separate harness needed.

### signal! Macro Syntax

The `signal!` macro emits metrics during test execution:

```rust
// Basic syntax variants:
vtr::signal!("metric_name", value, target: target_value, minimize);  // Lower is better
vtr::signal!("metric_name", value, target: target_value, maximize);  // Higher is better
vtr::signal!("metric_name", value, target: target_value);            // Target-specific

// With range (documentation-only, uses tuple syntax):
vtr::signal!("coverage", 0.85, range: (0.0, 1.0), target: 0.95, maximize);

// All arguments can be expressions:
vtr::signal!("latency", stats.p99(), target: config.max_latency, minimize);
```

**Direction semantics:**
- `minimize`: `target / value` (clamped 0..1) - latency, memory, errors
- `maximize`: `value / target` (clamped 0..1) - coverage, throughput, accuracy
- (omitted): Target-specific with tolerance - precision targets like frame timing

**Context requirement:** Signals require an active `VtrContext` (via `with_context()` or
`#[vtr::test]`). Signals emitted outside context are silently ignored (no panic).

### Basic Usage

```rust
#[cfg(test)]
mod tests {
    use vtr::prelude::*;

    #[vtr::test]
    fn connection_works() -> Result<(), Box<dyn std::error::Error>> {
        let session = connect()?;

        // Emit signals within tests
        vtr::signal!("latency_ms", session.latency_ms(), target: 100.0, minimize);
        vtr::checkpoint!("connected");

        Ok(())
    }

    #[vtr::test]
    fn window_management() {
        // Semantic traces for debugging
        vtr::state!("wm", "init" => "ready");

        let windows = list_windows();
        vtr::signal!("window_count", windows.len() as f64, target: 3.0, maximize);

        assert_eq!(windows.len(), 3);
    }
}
```

Run with `cargo test` - VTR produces rich output:

```
═══ VTR Report ═══
Score: 0.92 (target: 1.0)

Tests: 2 passed, 0 failed

Signals:
  latency:      85ms [████████░░] target=100ms ↓  ✓
  window_count: 3    [██████████] target=3     =  ✓

Trace:
  → connection_works
    ● connected
  ← connection_works ok (85ms)
  → window_management
    ◆ init → ready
  ← window_management ok (12ms)

Actions:
  • Coverage at 87% - add tests for error paths
  • Try adversarial: empty input, boundary values

Status: PASS (but improvements suggested)
```

### Multi-Dimensional Scoring

```rust
#[vtr::test]
fn performance_profile() {
    let stats = run_benchmark();

    // Multiple signals per test
    vtr::signal!("latency_p99", stats.p99_ms, target: 100.0, minimize);
    vtr::signal!("throughput", stats.rps, target: 1000.0, maximize);
    vtr::signal!("memory_mb", stats.peak_mb, target: 512.0, minimize);

    // VTR aggregates into vector signal automatically
}
```

### X11 Integration Test

```rust
use vtr::prelude::*;
use vtr::x11::{XSessionBuilder, Backend, Input, Ewmh, wait_for, button};

#[vtr::test]
#[vtr::requires(x11)]  // Skip if no X11 available
fn panel_receives_click() -> Result<(), Box<dyn std::error::Error>> {
    let session = XSessionBuilder::new()
        .backend(Backend::Xephyr)
        .build()?;

    vtr::boundary!("x11", "session_start");
    session.start()?;

    let input = Input::connect(&session.display())?;
    let ewmh = Ewmh::connect(&session.display())?;

    // Launch application
    let app = TestProcess::new("xfce4-panel")
        .env("DISPLAY", &session.display())
        .spawn()?;

    // Wait for window with timing signal
    let start = std::time::Instant::now();
    let window = wait_for(|| ewmh.find_window_by_name("Panel"))?;
    vtr::signal!("window_appear_ms", start.elapsed().as_millis() as f64, target: 1000.0, minimize);

    vtr::checkpoint!("panel visible");

    // Interact
    vtr::effect!("input", "click", x = 100, y = 50);
    input.move_to(100, 50)?;
    input.click(button::LEFT)?;

    // Verify
    let active = ewmh.get_active_window()?;
    assert_eq!(active, window);

    vtr::state!("test", "running" => "complete");
    Ok(())
}
```

### Meta-Review Trigger

```rust
use vtr::{MetaTrigger, TriggerContext, MetaReviewPrompter};

let trigger = MetaTrigger::PlateauedCoverage {
    attempts: 5,
    coverage: 0.85,
};

let context = TriggerContext {
    current: results.last().clone(),
    history: results.all(),
    attempts: 5,
    metadata: Default::default(),
};

if context.eval(&trigger) {
    let prompter = MetaReviewPrompter::new()
        .trigger(trigger)
        .context(context);

    let prompt = prompter.generate();
    println!("Meta-review needed:\n{}", prompt);
}
```

### The Emergent Loop

The improvement loop is **emergent**, not coded. VTR runs one-shot, the agent reacts:

```
┌─────────────────────────────────────────────────────────────┐
│  Agent runs: cargo test                                      │
│                    ↓                                         │
│  VTR outputs: Score 0.87, gaps in auth.rs, try empty input   │
│                    ↓                                         │
│  Agent reads output, decides what to do                      │
│                    ↓                                         │
│  Agent writes code: adds test for auth.rs error path         │
│                    ↓                                         │
│  Agent runs: cargo test                                      │
│                    ↓                                         │
│  VTR outputs: Score 0.91, mutation: flip == to != at line 52 │
│                    ↓                                         │
│  Agent strengthens assertion...                              │
│                    ↓                                         │
│  Loop continues until agent is satisfied                     │
└─────────────────────────────────────────────────────────────┘
```

VTR's job is to produce **rich enough output** that the agent knows:
- What's wrong (gaps, failures, weak tests)
- How wrong (normalized 0.0..1.0 distance from target)
- What direction to improve (maximize/minimize)
- Specific actions to try (coverage gaps, mutations, adversarial inputs)
- When to stop (all targets met, or plateau detected → meta-review)

The agent's agentic behavior creates the loop. VTR just needs to **telegraph clearly**.

## Harness API

The harness module (`vtr::harness`) provides the infrastructure for signal collection during tests.

### VtrContext

Thread-local context that collects signals during test execution:

```rust
use vtr::harness::{VtrContext, with_context, has_context, emit_signal};
use vtr::ScalarSignal;

// Execute code with signal collection
let (result, context) = with_context(|| {
    // Signals emitted here are captured
    vtr::signal!("latency_ms", 85.0, target: 100.0, minimize);
    vtr::signal!("coverage", 0.92, target: 0.95, maximize);
    42  // Return value
});

assert_eq!(result, 42);
assert_eq!(context.signals.len(), 2);

// Check context availability
assert!(!has_context());  // No context outside with_context()

// Manual signal emission (usually use signal! macro instead)
emit_signal(ScalarSignal::minimize("test", 1.0, 2.0));
```

**Key properties:**
- Thread-local storage (tests can run in parallel)
- Signals emitted outside `with_context()` are silently ignored
- `with_context()` returns both the closure result and the collected context

### VtrTestCase

Metadata for inventory-registered tests:

```rust
pub struct VtrTestCase {
    pub name: &'static str,           // "my_test"
    pub module: &'static str,         // "my_crate::tests"
    pub file: &'static str,           // "src/lib.rs"
    pub line: u32,                    // 42
    pub test_fn: fn() -> VtrTestResult,
    pub should_panic: bool,
    pub ignore: bool,
    pub timeout: Option<Duration>,
}
```

Tests marked with `#[vtr::test]` are automatically registered via `inventory::submit!`.

### VtrTestResult

Per-test execution outcome:

```rust
pub struct VtrTestResult {
    pub passed: bool,
    pub signals: Vec<ScalarSignal>,
    pub traces: Vec<TraceSnapshot>,
    pub duration: Duration,
    pub error: Option<String>,
}
```

Use `vtr::harness::run_test()` to execute a test function and capture results:

```rust
use vtr::harness::run_test;

let result = run_test(|| {
    vtr::signal!("metric", 0.9, target: 1.0, maximize);
    Ok::<_, std::io::Error>(())
});

assert!(result.passed);
assert_eq!(result.signals.len(), 1);
```

### VtrReport

Aggregated report from multiple test results:

```rust
use vtr::harness::VtrReport;

let report = VtrReport::from_results(vec![result1, result2, result3]);
report.print();  // Rich formatted output with colors, progress bars
```

Report includes:
- Test pass/fail summary
- Aggregate score across all signals
- Per-signal status with progress bars
- Suggested actions from NeverDone analysis

## Integration with Spaceship Ecosystem

VTR provides the **core logging infrastructure** for the spaceship ecosystem. The `spaceship-std`
crate provides thin wrappers with spaceship-specific paths.

```
┌────────────────────────────────────────────────────────────────┐
│  VTR (this crate)                                              │
│  Core logging: LoggingConfig, JournaldLayer,                   │
│  CompactingJournaldLayer, BufferedLayer, SIGHUP reload         │
└────────────────────────────────────────────────────────────────┘
                               │
                               │ depends on
                               ▼
┌────────────────────────────────────────────────────────────────┐
│  spaceship-std                                                 │
│  Thin wrappers: init_logging!, init_logging_tui!               │
│  Hardcoded paths: ~/Workspace/logging.toml                     │
└────────────────────────────────────────────────────────────────┘
```

### Logging Module

VTR's `logging` module provides generic logging initialization:

```rust
use vtr::logging::{LoggingConfig, LoggingArgs, init};
use std::path::PathBuf;

// Generic logging with custom paths
let config = LoggingConfig {
    component: "myapp",
    config_path: PathBuf::from("/custom/path/logging.toml"),
    level_cache_path: Some(PathBuf::from("/run/user/1000/myapp.level")),
};

vtr::init_logging!(config, &args);
```

**For spaceship applications**, use `spaceship_std::init_logging!` which provides
spaceship-specific paths automatically.

### Journald Layers

VTR provides two journald layers:

- **JournaldLayer**: Standard journald sink with level prefix in MESSAGE
- **CompactingJournaldLayer**: Consolidates duplicate entries with `×N` suffix

Both layers:
- Include VTR fields (VTR_DEPTH, VTR_SPAN_ID, VTR_STRUCTURAL_HASH, VTR_SEQ)
- Filter VTR internal fields from message output
- Support SYSLOG_IDENTIFIER for filtering

### TUI Buffering

For TUI applications, `BufferedLayer` defers log output until the TUI exits:

```rust
let _guard = vtr::logging::init_tui(config, "myapp", &args);
// ... run TUI ...
// Logs flush to stderr when _guard drops
```

### Logging Guidelines

```rust
use tracing::{info, warn, error, debug, trace};

info!(
    test = "connection",
    result = "pass",
    duration_ms = 120,
    "Connection test completed"
);

warn!(
    test = "coverage",
    current = 0.85,
    target = 0.95,
    gap = 0.10,
    "Coverage below target"
);
```

- Use structured fields (not string interpolation)
- Include test name, result, duration
- Emit signals as structured fields
- Use appropriate levels (trace/debug/info/warn/error)

### Service Integration

```rust
use vtr::x11::{TestProcess, Sandbox};

let sandbox = Sandbox::new()
    .env("DISPLAY", ":99")
    .activate()?;

// Start service
std::process::Command::new("systemctl")
    .args(&["--user", "start", "xfce4-panel"])
    .status()?;

// Wait for service to be active
let status = wait_for(|| {
    std::process::Command::new("systemctl")
        .args(&["--user", "is-active", "xfce4-panel"])
        .status()
        .ok()
        .map(|s| s.success())
        .unwrap_or(false)
})?;

// Run tests...

// Stop service
std::process::Command::new("systemctl")
    .args(&["--user", "stop", "xfce4-panel"])
    .status()?;
```

### Spaceship CLI Integration

```toml
# components.toml
[projects.my-plugin]
name = "my-plugin"
path = "Plugins/my-plugin"
build = "cargo build --release"
install = "cargo install --path ."
test = "cargo test --features vtr/x11"
```

Running tests:
```bash
spaceship test my-plugin  # Run VTR test suite
spaceship check my-plugin # Type check only
spaceship build my-plugin # Build without tests
```

### Claude Meta-Review Integration

```rust
fn invoke_analyst(prompt: &str) -> Result<String, Box<dyn std::error::Error>> {
    let output = std::process::Command::new("codex")
        .args(&["exec", "-"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()?;

    let mut stdin = output.stdin.as_ref().unwrap();
    std::io::Write::write_all(&mut stdin, prompt.as_bytes())?;

    let output = output.wait_with_output()?;
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}
```

Meta-review workflow:
1. Detect trigger condition (coverage plateau, etc.)
2. Generate structured prompt (context + request)
3. Invoke `codex exec` (analyst model)
4. Parse analyst recommendations
5. Apply changes or create tasks

## Async-Safe Depth Tracking

VTR uses **span-based depth tracking**, not thread-local storage. This is critical for async
code where tokio tasks migrate between threads.

### The Problem with Thread-Local Depth

Thread-local depth counters break in async contexts:

```
Task A starts on thread 1, depth=0 → 1
Task A awaits, gets parked
Task B runs on thread 1, depth=1 → 2  // Wrong! Inherits A's depth
Task A resumes on thread 2, depth=0   // Wrong! Lost its depth
```

### The Solution: Span Ancestry

VtrLayer computes depth by walking the span ancestry chain:

```rust
// In VtrLayer::on_event()
let depth = ctx.event_scope(event)
    .map_or(0, |scope| scope.count()) as u32;
```

Each span represents one level of nesting. When an async task migrates threads, its span
context travels with it. The depth is always correct because it's computed from the logical
call structure, not the physical thread stack.

### How It Works

```
┌─────────────────────────────────────────────────────────────────┐
│  Thread 1               Thread 2               Thread 3        │
├─────────────────────────────────────────────────────────────────┤
│  span A (depth 0)       span B (depth 0)       span C (depth 0)│
│    │                      │                      │             │
│    ├─ span A1 (depth 1)   ├─ span B1 (depth 1)  │             │
│    │    │                 │    │                │             │
│    │    └─ event ────────►│────►  resumes here  │             │
│    │        depth = 2     │      depth = 2 ✓    │             │
│    │                      │      (span count)   │             │
└─────────────────────────────────────────────────────────────────┘
```

When an event is emitted, VTR counts the spans in the current scope. This count IS the
depth, and it's always correct regardless of which thread the task is running on.

### Correlation IDs for Parallel Operations

For operations that span multiple async tasks, VTR extracts correlation IDs from span
extensions:

```rust
// Walk up the span ancestry looking for correlation ID
let trace_id = ctx.event_scope(event).and_then(|scope| {
    for span in scope {
        if let Some(correlation) = span.extensions().get::<CorrelationId>() {
            return Some(correlation.0.clone());
        }
    }
    None
});
```

This enables filtering ring buffer events by logical operation, even when multiple
parallel operations interleave their traces.

### Usage

No special setup required. Use `#[tracing::instrument]` or VTR's semantic macros and depth
tracking Just Works:

```rust
#[tracing::instrument]
async fn outer() {
    // depth = 1
    vtr::checkpoint!("outer started");

    inner().await;  // Task may migrate threads here

    vtr::checkpoint!("outer finished");  // depth still = 1
}

#[tracing::instrument]
async fn inner() {
    // depth = 2, regardless of which thread we're on
    vtr::effect!("io", "read", path = "/data");
}
```

## VTR: THE Tracing Library for AI-Assisted Development

VTR is not just another logging framework. It's the **canonical tracing infrastructure**
for AI-assisted development workflows where agents (like Claude Code) debug and improve
code based on execution traces.

### Why VTR Exists

Traditional logging is designed for humans. AI agents need:

1. **Structured traces**: Not strings to parse, but typed events with known schemas
2. **Depth visualization**: Call trees that show execution structure at a glance
3. **Semantic categories**: Not just severity (info/debug/warn) but meaning (state/decision/effect)
4. **Ring buffers**: Full verbosity capture with zero cost until failure
5. **Correlation IDs**: Track logical operations across async boundaries
6. **Reward signals**: Continuous metrics, not just pass/fail

VTR provides all of this in a cohesive package optimized for the AI-assisted development
loop: run tests → read traces → fix code → repeat.

### The AI Development Loop

```
┌─────────────────────────────────────────────────────────────┐
│  1. Agent runs: cargo test                                    │
│                    ↓                                         │
│  2. VTR outputs: structured trace with depth, semantics      │
│                    ↓                                         │
│  3. Agent reads trace, locates issue via structure           │
│                    ↓                                         │
│  4. Agent fixes code, guided by trace context                │
│                    ↓                                         │
│  5. Loop until traces show correct behavior                  │
└─────────────────────────────────────────────────────────────┘
```

VTR's job is to make step 3 trivial. The trace should tell the complete story of
what happened, where it happened, and why it matters.

## Babel Integration Example

Babel (the Claude Code session orchestrator) demonstrates full VTR integration for a
production async Rust daemon.

### Cargo.toml Dependencies

```toml
# VTR tracing - structured semantic traces with depth visualization
# Provides semantic macros: state!, decision!, boundary!, effect!, checkpoint!
# VtrLayer captures events to ring buffer for parallel operation debugging
vtr = { path = "../../Lib/vtr" }
once_cell = "1"  # Lazy static initialization for VTR buffer

# Logging foundation
spaceship-std = { version = "0.1", path = "../../Lib/spaceship-std" }
tracing = "0.1"
```

### Ring Buffer Setup

```rust
use vtr::trace::{VtrLayer, RingBuffer, TraceSnapshot};
use std::sync::{Arc, Mutex};

/// VTR ring buffer capacity - 50K events for substantial parallel operation history
const VTR_BUFFER_CAPACITY: usize = 50_000;

/// Global VTR buffer handle - captures all tracing events for debugging
pub static VTR_BUFFER: once_cell::sync::OnceCell<Arc<Mutex<RingBuffer<TraceSnapshot>>>> =
    once_cell::sync::OnceCell::new();

/// Get the VTR ring buffer handle for event inspection
/// Returns None if daemon logging hasn't been initialized yet
pub fn vtr_buffer() -> Option<Arc<Mutex<RingBuffer<TraceSnapshot>>>> {
    VTR_BUFFER.get().cloned()
}
```

### Semantic Trace Usage

```rust
use vtr::{effect, state, decision, checkpoint, boundary, trace_error, scope};

// State machine transitions - yellow diamond marker
state!("session", format!("{:?}", old_state) => format!("{:?}", new_state),
    kitty_id = window.kitty_id,
    workspace = workspace
);

// Checkpoints - green dot marker for milestones
checkpoint!("session_discovered",
    kitty_id = window.kitty_id,
    session = short_id,
    title = truncated_title
);

// Boundary crossings - magenta, marks external domain entry
boundary!("kitty", "get_scrollback", socket = socket);
boundary!("xfconf", "set", property = property, value = value);
boundary!("wmctrl", "move-to-workspace", window = id, workspace = ws);

// Effects - red exclamation, marks side effects
effect!("ipc", "send", event = event_name, subscribers = count);

// Scoped operations - groups related events
vtr::scope!("poll_cycle", {
    // All events inside share the scope context
    process_windows().await;
    update_fingerprints().await;
});
```

### Why This Matters for Babel

Babel orchestrates multiple parallel async operations:
- Watching kitty panes (polling)
- Watching ~/.claude (inotify)
- Processing IPC requests (concurrent)
- Matching fingerprints (CPU-intensive)

Without VTR's async-safe depth tracking and ring buffer, debugging these interleaved
operations would be nearly impossible. With VTR:

1. **Depth shows structure**: Even as tasks hop threads, trace depth accurately reflects
   logical nesting
2. **Ring buffer captures history**: On error, dump last 50K events for full context
3. **Semantic markers guide analysis**: Looking for state changes? Filter by `◆`.
   Looking for external calls? Filter by `boundary`.

### Reading Babel's Traces

```
14:30:00.123 → poll_cycle
14:30:00.124   ┃ boundary: kitty::list_windows socket="/tmp/kitty-1000-0"
14:30:00.130   ◆ state: session Idle → Thinking kitty_id=42 workspace=3
14:30:00.131   ● checkpoint: session_discovered kitty_id=42 session=a1b2c3d4
14:30:00.132   ┃ boundary: xfconf::set property="/title/3" value="claude - project"
14:30:00.140 ← poll_cycle
```

The trace tells the story: poll cycle ran, queried kitty, detected state change,
discovered session, updated XFCE title. Each line is situated in the code, each
marker tells you what kind of operation occurred.

## Design Principles

### 1. Continuous Over Binary

Prefer continuous metrics (0.0..1.0) over binary (pass/fail):
- Enables gradient-based optimization
- Provides partial credit
- Guides incremental improvement
- Supports multi-objective balancing

### 2. Multi-Dimensional Over Scalar

Prefer multiple dimensions over single aggregate score:
- Avoids hiding trade-offs
- Enables targeted optimization
- Supports different priorities
- Reveals blind spots

### 3. Contextual Over Generic

Prefer test-specific guidance over generic advice:
- References actual code locations
- Suggests concrete next steps
- Leverages historical context
- Adapts to current state

### 4. Never Done Over Done

Prefer continuous improvement over completion:
- Suggests improvements even when passing
- Identifies coverage gaps
- Proposes mutation testing
- Generates adversarial inputs

### 5. Traceable Over Opaque

Prefer detailed traces over summary results:
- Captures execution chronology
- Enables replay and debugging
- Supports root cause analysis
- Provides learning corpus

## Implementation Status

The following features are **implemented and working**:

| Component | Status | Notes |
|-----------|--------|-------|
| Signal types (Scalar, Binary, Vector, Gradient) | ✅ Complete | `src/signals/` |
| `#[vtr::test]` attribute macro | ✅ Complete | `vtr-macros/` |
| `signal!` declarative macro | ✅ Complete | `src/harness/macros.rs` |
| Thread-local VtrContext | ✅ Complete | `src/harness/context.rs` |
| VtrReport with rich formatting | ✅ Complete | `src/harness/report.rs` |
| TestCollector & TestResults | ✅ Complete | `src/collector.rs` |
| Semantic trace macros | ✅ Complete | `src/trace/macros.rs` |
| VtrLayer & VtrFormat | ✅ Complete | `src/trace/layer.rs`, `format.rs` |
| RingBuffer for adaptive tracing | ✅ Complete | `src/trace/buffer.rs` |
| NeverDone recurrence | ✅ Complete | `src/recurrence/` |
| MetaTrigger & PromptTemplate | ✅ Complete | `src/prompts/` |
| X11 domain (feature-gated) | ✅ Complete | `src/x11/` |

**Workspace structure:**
```
Lib/vtr/
├── Cargo.toml              # Workspace root
├── src/                    # Main vtr crate
├── vtr-macros/             # Proc-macro crate (#[vtr::test])
├── tests/                  # Integration tests
├── examples/               # Usage examples
└── docs/                   # Additional documentation
```

## Future Directions

The following are **vision/roadmap** items not yet implemented:

### Reward Learning

Train reward models from human feedback:
- Collect developer preferences (good/bad test suites)
- Learn what makes tests valuable
- Predict test quality before running
- Suggest high-value tests to write

### Adversarial Co-Evolution

Tests and code co-evolve competitively:
- Tests find bugs → code fixes bugs
- Code improves → tests get harder
- Adversarial inputs → robust code
- Never-ending improvement cycle

### Meta-Learning

Learn which improvement strategies work:
- Track success rates of different hints
- Adapt strategies based on project type
- Transfer learning across projects
- Personalize to developer style

### Distributed Testing

Scale VTR across multiple machines:
- Parallel test execution
- Distributed X11 sessions
- Aggregated reward vectors
- Federated prompt generation

---

VTR is designed for AI-assisted development where tests guide improvement,
not just verify correctness. By providing rich signals, contextual prompts,
and continuous improvement suggestions, VTR helps AI agents build better
software faster.

For more examples, see the `tests/` directory.
For integration guides, see project-specific CLAUDE.md files.
