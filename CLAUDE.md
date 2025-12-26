# VTR: Verifier-Trace-Reward Orchestration Protocol

VTR is a multi-dimensional testing framework designed for AI-assisted development.
Instead of binary pass/fail, tests produce continuous metrics, traces, and contextual
prompts that guide improvement toward perfection.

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

## Example Usage Patterns

### Basic Test Suite

```rust
use vtr::{TestCollector, TestResult};

let results = TestCollector::new("Integration Tests")
    .add(TestResult::pass("Setup", "initialized"))
    .check("Connection", "connected", "failed", || {
        // connection logic
        true
    })
    .add(TestResult::fail("Teardown", "cleanup failed"))
    .finish();

results.print();
if !results.all_passed() {
    std::process::exit(1);
}
```

### Multi-Dimensional Scoring

```rust
use vtr::{TestCollector, ScalarSignal, Direction};

let results = TestCollector::new("Performance Tests")
    .add_signal(
        ScalarSignal::new("Latency")
            .value(120.0)
            .range(0.0, 200.0)
            .target(100.0)
            .direction(Direction::Minimize)
    )
    .add_signal(
        ScalarSignal::new("Throughput")
            .value(850.0)
            .range(0.0, 1000.0)
            .target(900.0)
            .direction(Direction::Maximize)
    )
    .finish();

let aggregate = results.reward_vector().aggregate();
println!("Overall score: {:.2}", aggregate);
```

### X11 Integration Test

```rust
use vtr::x11::{XSessionBuilder, Backend, Input, Ewmh, wait_for};

let session = XSessionBuilder::new()
    .backend(Backend::Xephyr)
    .build()?;

session.start()?;

let input = Input::connect(&session.display())?;
let ewmh = Ewmh::connect(&session.display())?;

// Launch application
let app = TestProcess::new("xfce4-panel")
    .env("DISPLAY", &session.display())
    .spawn()?;

// Wait for window
let window = wait_for(|| ewmh.find_window_by_name("Panel"))?;

// Interact
input.move_to(100, 50)?;
input.click(button::LEFT)?;

// Verify
let active = ewmh.get_active_window()?;
assert_eq!(active, window);

session.stop()?;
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

### Never Done Loop

```rust
use vtr::{NeverDone, ActionKind};

let never_done = NeverDone::new()
    .coverage_target(0.95)
    .mutation_score_target(0.80);

loop {
    let results = run_tests();

    if results.all_passed() {
        let actions = never_done.generate_actions(&results);

        if actions.is_empty() {
            println!("✅ All targets met!");
            break;
        }

        for action in actions {
            match action.kind {
                ActionKind::Prompt => {
                    println!("💭 {}", action.message);
                }
                ActionKind::Task => {
                    println!("📋 TODO: {}", action.message);
                }
                ActionKind::MetaReview => {
                    println!("🔍 Meta-review: {}", action.message);
                    invoke_analyst(&action.message)?;
                }
                ActionKind::Commit => {
                    println!("✅ {}", action.message);
                    git_commit(&action.message)?;
                }
            }
        }
    } else {
        println!("❌ Tests failed, fixing...");
    }
}
```

## Integration with Spaceship Ecosystem

VTR is designed to integrate with the spaceship ecosystem:

- **Logging**: All VTR events use `tracing` with `journald` sink
- **Services**: VTR tests can manage systemd user services
- **Spaceship CLI**: `spaceship test` runs VTR test suites
- **Claude Integration**: Meta-review prompts invoke `codex exec`

### Logging Standard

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

Logging guidelines:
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

## Future Directions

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
