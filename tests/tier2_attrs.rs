//! Integration tests for Tier 2 instrumentation attributes
//!
//! Tests for #[vtr::branches], #[vtr::state_machine], #[vtr::async_lifecycle], #[vtr::resource]

use vtr::{async_lifecycle, branches, resource, state_machine};

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// #[vtr::branches] TESTS
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

/// Simple if/else instrumentation
#[branches]
fn authorize(role: &str) -> bool {
    if role == "admin" {
        true
    } else {
        false
    }
}

#[test]
fn test_branches_simple_if() {
    assert!(authorize("admin"));
    assert!(!authorize("user"));
}

/// Match expression instrumentation
#[derive(Debug, Clone, PartialEq)]
enum Message {
    Start,
    Stop,
    Ping(u32),
}

#[derive(Debug, Clone, PartialEq)]
enum Action {
    Begin,
    End,
    Pong(u32),
}

#[branches]
fn handle_message(msg: Message) -> Action {
    match msg {
        Message::Start => Action::Begin,
        Message::Stop => Action::End,
        Message::Ping(n) => Action::Pong(n),
    }
}

#[test]
fn test_branches_match() {
    assert_eq!(handle_message(Message::Start), Action::Begin);
    assert_eq!(handle_message(Message::Stop), Action::End);
    assert_eq!(handle_message(Message::Ping(42)), Action::Pong(42));
}

/// Nested if/else chains
#[branches]
fn categorize(n: i32) -> &'static str {
    if n < 0 {
        "negative"
    } else if n == 0 {
        "zero"
    } else if n < 10 {
        "small"
    } else {
        "large"
    }
}

#[test]
fn test_branches_nested_if() {
    assert_eq!(categorize(-5), "negative");
    assert_eq!(categorize(0), "zero");
    assert_eq!(categorize(5), "small");
    assert_eq!(categorize(100), "large");
}

/// If inside loop
#[branches]
fn count_positives(nums: &[i32]) -> usize {
    let mut count = 0;
    for n in nums {
        if *n > 0 {
            count += 1;
        }
    }
    count
}

#[test]
fn test_branches_in_loop() {
    assert_eq!(count_positives(&[-1, 0, 1, 2, -3, 4]), 3);
}

/// Match with guards
#[branches]
fn classify_pair(a: i32, b: i32) -> &'static str {
    match (a, b) {
        (x, y) if x == y => "equal",
        (x, y) if x > y => "first larger",
        _ => "second larger",
    }
}

#[test]
fn test_branches_match_guards() {
    assert_eq!(classify_pair(5, 5), "equal");
    assert_eq!(classify_pair(10, 3), "first larger");
    assert_eq!(classify_pair(2, 8), "second larger");
}

/// Custom name override
#[branches("access_check")]
fn check_access(level: u32) -> bool {
    if level >= 5 {
        true
    } else {
        false
    }
}

#[test]
fn test_branches_name_override() {
    assert!(check_access(10));
    assert!(!check_access(2));
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// #[vtr::state_machine] TESTS
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

#[derive(Debug, Clone, PartialEq)]
enum ConnectionState {
    Disconnected,
    Connecting,
    Connected,
    Failed,
}

struct Connection {
    state: ConnectionState,
    attempts: u32,
}

impl Connection {
    fn new() -> Self {
        Self {
            state: ConnectionState::Disconnected,
            attempts: 0,
        }
    }

    #[state_machine("connection", observe = "self.state")]
    fn connect(&mut self) -> bool {
        self.attempts += 1;
        self.state = ConnectionState::Connecting;
        // Simulate success on 3rd attempt
        if self.attempts >= 3 {
            self.state = ConnectionState::Connected;
            true
        } else {
            self.state = ConnectionState::Disconnected;
            false
        }
    }

    #[state_machine("connection", observe = "self.state")]
    fn disconnect(&mut self) {
        self.state = ConnectionState::Disconnected;
        self.attempts = 0;
    }

    #[state_machine("connection", observe = "self.state")]
    fn fail(&mut self) {
        self.state = ConnectionState::Failed;
    }
}

#[test]
fn test_state_machine_transitions() {
    let mut conn = Connection::new();
    assert_eq!(conn.state, ConnectionState::Disconnected);

    // First two attempts fail
    assert!(!conn.connect());
    assert_eq!(conn.state, ConnectionState::Disconnected);

    assert!(!conn.connect());
    assert_eq!(conn.state, ConnectionState::Disconnected);

    // Third attempt succeeds
    assert!(conn.connect());
    assert_eq!(conn.state, ConnectionState::Connected);

    // Disconnect
    conn.disconnect();
    assert_eq!(conn.state, ConnectionState::Disconnected);
}

#[test]
fn test_state_machine_fail() {
    let mut conn = Connection::new();
    conn.fail();
    assert_eq!(conn.state, ConnectionState::Failed);
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// COMPOSITION TESTS (Tier 1 + Tier 2 together)
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

#[derive(Debug, Clone, PartialEq)]
enum ProcessState {
    Idle,
    Running,
    Complete,
}

struct Processor {
    state: ProcessState,
}

impl Processor {
    fn new() -> Self {
        Self {
            state: ProcessState::Idle,
        }
    }

    /// Combines state_machine with branches for full visibility
    #[state_machine("processor", observe = "self.state")]
    #[branches]
    fn process(&mut self, input: i32) -> Result<i32, &'static str> {
        self.state = ProcessState::Running;

        let result = if input < 0 {
            Err("negative input")
        } else if input == 0 {
            Ok(0)
        } else {
            Ok(input * 2)
        };

        match &result {
            Ok(_) => self.state = ProcessState::Complete,
            Err(_) => self.state = ProcessState::Idle,
        }

        result
    }
}

#[test]
fn test_composition() {
    let mut proc = Processor::new();

    assert_eq!(proc.process(5), Ok(10));
    assert_eq!(proc.state, ProcessState::Complete);

    proc.state = ProcessState::Idle;
    assert_eq!(proc.process(-1), Err("negative input"));
    assert_eq!(proc.state, ProcessState::Idle);
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// #[vtr::async_lifecycle] TESTS
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

/// Simple async function with lifecycle tracking
#[async_lifecycle]
async fn fetch_value(id: u32) -> u32 {
    // Simulated async work
    id * 2
}

/// Async function returning Result
#[async_lifecycle]
async fn try_fetch(id: u32) -> Result<u32, &'static str> {
    if id == 0 {
        Err("invalid id")
    } else {
        Ok(id * 2)
    }
}

/// Async with custom name
#[async_lifecycle("custom_fetcher")]
async fn another_fetch(x: i32) -> i32 {
    x + 1
}

#[test]
fn test_async_lifecycle_simple() {
    // Use a simple executor to run the future
    let result = futures::executor::block_on(fetch_value(21));
    assert_eq!(result, 42);
}

#[test]
fn test_async_lifecycle_result_ok() {
    let result = futures::executor::block_on(try_fetch(21));
    assert_eq!(result, Ok(42));
}

#[test]
fn test_async_lifecycle_result_err() {
    let result = futures::executor::block_on(try_fetch(0));
    assert_eq!(result, Err("invalid id"));
}

#[test]
fn test_async_lifecycle_custom_name() {
    let result = futures::executor::block_on(another_fetch(41));
    assert_eq!(result, 42);
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// #[vtr::resource] TESTS
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

struct Pool {
    available: std::cell::Cell<u32>,
}

impl Pool {
    fn new(count: u32) -> Self {
        Self {
            available: std::cell::Cell::new(count),
        }
    }

    #[resource("connection")]
    fn with_connection<F, R>(&self, f: F) -> R
    where
        F: FnOnce(u32) -> R,
    {
        let conn_id = self.available.get();
        self.available.set(conn_id.saturating_sub(1));
        let result = f(conn_id);
        self.available.set(self.available.get() + 1);
        result
    }
}

#[test]
fn test_resource_sync() {
    let pool = Pool::new(5);

    let result = pool.with_connection(|conn_id| {
        assert!(conn_id > 0);
        conn_id * 10
    });

    assert_eq!(result, 50);
    assert_eq!(pool.available.get(), 5); // Connection released
}

/// Async resource usage
struct AsyncPool {
    count: u32,
}

impl AsyncPool {
    fn new(count: u32) -> Self {
        Self { count }
    }

    #[resource("async_connection")]
    async fn with_async_connection(&self) -> u32 {
        // Simulate async acquire/use/release
        self.count * 2
    }
}

#[test]
fn test_resource_async() {
    let pool = AsyncPool::new(21);
    let result = futures::executor::block_on(pool.with_async_connection());
    assert_eq!(result, 42);
}
