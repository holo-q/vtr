//! Proc-macros for VTR test framework and instrumentation
//!
//! ## Test Framework
//!
//! Provides `#[vtr::test]` attribute macro that:
//! - Preserves the original test function
//! - Generates a wrapper that returns VtrTestResult
//! - Registers the test with inventory at compile time
//!
//! ## Instrumentation Attributes (Tier 1)
//!
//! Lightweight, production-safe instrumentation.
//!
//! Note: Attributes use `on_` prefix to avoid conflicts with declarative macros:
//! - `checkpoint!("name")` - inline checkpoint (declarative macro)
//! - `#[on_checkpoint("name")]` - function-level checkpoint (attribute)
//!
//! | Attribute | Declarative Macro | Purpose |
//! |-----------|-------------------|---------|
//! | `#[vtr::on_checkpoint("name")]` | `checkpoint!("name")` | Emit checkpoint |
//! | `#[vtr::on_boundary("system")]` | `boundary!("system", "op")` | Emit boundary crossing |
//! | `#[vtr::on_effect("kind")]` | `effect!("kind", "op")` | Emit side effect |
//! | `#[vtr::instrument]` | (none) | Entry/exit with timing |
//! | `#[vtr::trace_errors]` | `trace_error!("msg")` | Emit on Result::Err |
//!
//! # Example
//!
//! ```ignore
//! #[vtr::on_boundary("database")]
//! #[vtr::trace_errors]
//! async fn fetch_user(id: u32) -> Result<User, DbError> {
//!     // boundary! emitted on entry
//!     // trace_error! emitted if Err returned
//!     db.query(id).await
//! }
//! ```

use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote, ToTokens};
use syn::{parse_macro_input, ItemFn, ReturnType};

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// TEST FRAMEWORK
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

/// The `#[vtr::test]` attribute macro
///
/// Marks a function as a VTR test. The function can return either:
/// - `()` (unit type)
/// - `Result<(), E>` where E: std::error::Error
///
/// # Attributes
///
/// - `#[vtr::test]` - basic test
/// - `#[vtr::test(ignore)]` - ignored test
/// - `#[vtr::test(should_panic)]` - test that should panic
/// - `#[vtr::test(timeout = "5s")]` - test with timeout
///
/// # Example
///
/// ```ignore
/// use vtr::prelude::*;
///
/// #[vtr::test]
/// fn connection_works() -> Result<(), Box<dyn std::error::Error>> {
///     let session = connect()?;
///     vtr::signal!("latency", session.latency_ms(), target: 100.0, minimize);
///     Ok(())
/// }
///
/// #[vtr::test(ignore)]
/// fn slow_test() {
///     std::thread::sleep(std::time::Duration::from_secs(60));
/// }
/// ```
#[proc_macro_attribute]
pub fn test(attr: TokenStream, item: TokenStream) -> TokenStream {
    let attrs = parse_macro_input!(attr as TestAttributes);
    let input = parse_macro_input!(item as ItemFn);

    expand_vtr_test(attrs, input)
        .unwrap_or_else(|e| e.to_compile_error())
        .into()
}

/// Parsed attributes from #[vtr::test(...)]
#[derive(Default)]
struct TestAttributes {
    ignore: bool,
    should_panic: bool,
    timeout: Option<String>,
}

impl syn::parse::Parse for TestAttributes {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        let mut attrs = TestAttributes::default();

        while !input.is_empty() {
            let ident: syn::Ident = input.parse()?;

            match ident.to_string().as_str() {
                "ignore" => attrs.ignore = true,
                "should_panic" => attrs.should_panic = true,
                "timeout" => {
                    input.parse::<syn::Token![=]>()?;
                    let lit: syn::LitStr = input.parse()?;
                    attrs.timeout = Some(lit.value());
                }
                _ => return Err(syn::Error::new(ident.span(), "unknown attribute")),
            }

            if !input.is_empty() {
                input.parse::<syn::Token![,]>()?;
            }
        }

        Ok(attrs)
    }
}

fn expand_vtr_test(attrs: TestAttributes, input: ItemFn) -> syn::Result<TokenStream2> {
    let fn_name = &input.sig.ident;
    let fn_name_str = fn_name.to_string();
    let wrapper_name = format_ident!("__vtr_wrapper_{}", fn_name);

    // Determine if function returns Result or ()
    let returns_result = matches!(&input.sig.output, ReturnType::Type(_, ty)
        if ty.to_token_stream().to_string().contains("Result"));

    // Generate the wrapper call
    let test_call = if returns_result {
        quote! {
            vtr::harness::run_test(|| #fn_name())
        }
    } else {
        quote! {
            vtr::harness::run_test_unit(|| #fn_name())
        }
    };

    // Handle timeout attribute
    let timeout_expr = match &attrs.timeout {
        Some(s) => {
            let duration = parse_duration(s)?;
            quote! { Some(#duration) }
        }
        None => quote! { None },
    };

    let ignore = attrs.ignore;
    let should_panic = attrs.should_panic;

    let expanded = quote! {
        #input

        fn #wrapper_name() -> vtr::harness::VtrTestResult {
            #test_call
        }

        ::inventory::submit! {
            vtr::harness::VtrTestCase {
                name: #fn_name_str,
                module: module_path!(),
                file: file!(),
                line: line!(),
                test_fn: #wrapper_name,
                should_panic: #should_panic,
                ignore: #ignore,
                timeout: #timeout_expr,
            }
        }
    };

    Ok(expanded)
}

/// Parse a duration string like "5s", "100ms", "2m"
fn parse_duration(s: &str) -> syn::Result<TokenStream2> {
    let s = s.trim();

    if let Some(secs) = s.strip_suffix('s') {
        if let Some(ms) = secs.strip_suffix('m') {
            let ms: u64 = ms.parse().map_err(|_| {
                syn::Error::new(proc_macro2::Span::call_site(), "invalid milliseconds")
            })?;
            return Ok(quote! { std::time::Duration::from_millis(#ms) });
        }
        let secs: u64 = secs.parse().map_err(|_| {
            syn::Error::new(proc_macro2::Span::call_site(), "invalid seconds")
        })?;
        return Ok(quote! { std::time::Duration::from_secs(#secs) });
    }

    if let Some(mins) = s.strip_suffix('m') {
        let mins: u64 = mins.parse().map_err(|_| {
            syn::Error::new(proc_macro2::Span::call_site(), "invalid minutes")
        })?;
        return Ok(quote! { std::time::Duration::from_secs(#mins * 60) });
    }

    Err(syn::Error::new(
        proc_macro2::Span::call_site(),
        "invalid duration format (use '5s', '100ms', or '2m')",
    ))
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// TIER 1: LIGHTWEIGHT INSTRUMENTATION
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

/// Emit a checkpoint on function entry
///
/// Named `on_checkpoint` to avoid conflict with the `checkpoint!` declarative macro.
/// Use `checkpoint!("name")` for inline checkpoints, use `#[on_checkpoint("name")]`
/// for function-level instrumentation.
///
/// # Example
///
/// ```ignore
/// #[vtr::on_checkpoint("request_received")]
/// fn handle_request(req: Request) -> Response {
///     // Emits: ● request_received
///     process(req)
/// }
///
/// #[vtr::on_checkpoint("db_query", table = "users")]
/// fn query_users() -> Vec<User> {
///     // Emits: ● db_query table="users"
/// }
/// ```
#[proc_macro_attribute]
pub fn on_checkpoint(attr: TokenStream, item: TokenStream) -> TokenStream {
    let args = parse_macro_input!(attr as CheckpointArgs);
    let input = parse_macro_input!(item as ItemFn);

    expand_checkpoint(args, input)
        .unwrap_or_else(|e| e.to_compile_error())
        .into()
}

struct CheckpointArgs {
    name: syn::LitStr,
    fields: Vec<(syn::Ident, syn::Expr)>,
}

impl syn::parse::Parse for CheckpointArgs {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        let name: syn::LitStr = input.parse()?;
        let mut fields = Vec::new();

        while !input.is_empty() {
            input.parse::<syn::Token![,]>()?;
            if input.is_empty() {
                break;
            }
            let key: syn::Ident = input.parse()?;
            input.parse::<syn::Token![=]>()?;
            let value: syn::Expr = input.parse()?;
            fields.push((key, value));
        }

        Ok(CheckpointArgs { name, fields })
    }
}

fn expand_checkpoint(args: CheckpointArgs, input: ItemFn) -> syn::Result<TokenStream2> {
    let CheckpointArgs { name, fields } = args;

    let attrs = &input.attrs;
    let vis = &input.vis;
    let sig = &input.sig;
    let block = &input.block;

    let checkpoint_call = if fields.is_empty() {
        quote! {
            vtr::checkpoint!(#name);
        }
    } else {
        let field_tokens: Vec<_> = fields
            .iter()
            .map(|(k, v)| quote! { #k = #v })
            .collect();
        quote! {
            vtr::checkpoint!(#name, #(#field_tokens),*);
        }
    };

    Ok(quote! {
        #(#attrs)*
        #vis #sig {
            #checkpoint_call
            #block
        }
    })
}

/// Emit a boundary crossing on function entry
///
/// Named `on_boundary` to avoid conflict with the `boundary!` declarative macro.
/// Use `boundary!("system", "op")` for inline boundaries, use `#[on_boundary("system")]`
/// for function-level instrumentation.
///
/// # Example
///
/// ```ignore
/// #[vtr::on_boundary("database")]
/// async fn fetch_user(id: u32) -> Result<User, Error> {
///     // Emits: ┃ database::fetch_user
///     db.query(id).await
/// }
///
/// #[vtr::on_boundary("redis", op = "cache_lookup")]
/// fn get_cached(key: &str) -> Option<Value> {
///     // Emits: ┃ redis::cache_lookup
/// }
/// ```
#[proc_macro_attribute]
pub fn on_boundary(attr: TokenStream, item: TokenStream) -> TokenStream {
    let args = parse_macro_input!(attr as BoundaryArgs);
    let input = parse_macro_input!(item as ItemFn);

    expand_boundary(args, input)
        .unwrap_or_else(|e| e.to_compile_error())
        .into()
}

struct BoundaryArgs {
    system: syn::LitStr,
    op: Option<syn::LitStr>,
    fields: Vec<(syn::Ident, syn::Expr)>,
}

impl syn::parse::Parse for BoundaryArgs {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        let system: syn::LitStr = input.parse()?;
        let mut op = None;
        let mut fields = Vec::new();

        while !input.is_empty() {
            input.parse::<syn::Token![,]>()?;
            if input.is_empty() {
                break;
            }
            let key: syn::Ident = input.parse()?;
            input.parse::<syn::Token![=]>()?;

            if key == "op" {
                op = Some(input.parse()?);
            } else {
                let value: syn::Expr = input.parse()?;
                fields.push((key, value));
            }
        }

        Ok(BoundaryArgs { system, op, fields })
    }
}

fn expand_boundary(args: BoundaryArgs, input: ItemFn) -> syn::Result<TokenStream2> {
    let BoundaryArgs { system, op, fields } = args;

    let attrs = &input.attrs;
    let vis = &input.vis;
    let sig = &input.sig;
    let block = &input.block;
    let fn_name = &sig.ident;
    let fn_name_str = fn_name.to_string();

    // Use provided op or default to function name
    let op_str = op
        .map(|lit| lit.value())
        .unwrap_or_else(|| fn_name_str.clone());

    let boundary_call = if fields.is_empty() {
        quote! {
            vtr::boundary!(#system, #op_str);
        }
    } else {
        let field_tokens: Vec<_> = fields
            .iter()
            .map(|(k, v)| quote! { #k = #v })
            .collect();
        quote! {
            vtr::boundary!(#system, #op_str, #(#field_tokens),*);
        }
    };

    Ok(quote! {
        #(#attrs)*
        #vis #sig {
            #boundary_call
            #block
        }
    })
}

/// Emit an effect on function entry
///
/// Named `on_effect` to avoid conflict with the `effect!` declarative macro.
/// Use `effect!("kind", "op")` for inline effects, use `#[on_effect("kind")]`
/// for function-level instrumentation.
///
/// # Example
///
/// ```ignore
/// #[vtr::on_effect("io", op = "write_file")]
/// fn save_config(config: &Config) -> Result<(), Error> {
///     // Emits: ! io::write_file
///     fs::write("config.json", config.to_json())?
/// }
///
/// #[vtr::on_effect("db")]
/// fn insert_user(user: &User) -> Result<u64, Error> {
///     // Emits: ! db::insert_user
/// }
/// ```
#[proc_macro_attribute]
pub fn on_effect(attr: TokenStream, item: TokenStream) -> TokenStream {
    let args = parse_macro_input!(attr as EffectArgs);
    let input = parse_macro_input!(item as ItemFn);

    expand_effect(args, input)
        .unwrap_or_else(|e| e.to_compile_error())
        .into()
}

struct EffectArgs {
    kind: syn::LitStr,
    op: Option<syn::LitStr>,
    fields: Vec<(syn::Ident, syn::Expr)>,
}

impl syn::parse::Parse for EffectArgs {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        let kind: syn::LitStr = input.parse()?;
        let mut op = None;
        let mut fields = Vec::new();

        while !input.is_empty() {
            input.parse::<syn::Token![,]>()?;
            if input.is_empty() {
                break;
            }
            let key: syn::Ident = input.parse()?;
            input.parse::<syn::Token![=]>()?;

            if key == "op" {
                op = Some(input.parse()?);
            } else {
                let value: syn::Expr = input.parse()?;
                fields.push((key, value));
            }
        }

        Ok(EffectArgs { kind, op, fields })
    }
}

fn expand_effect(args: EffectArgs, input: ItemFn) -> syn::Result<TokenStream2> {
    let EffectArgs { kind, op, fields } = args;

    let attrs = &input.attrs;
    let vis = &input.vis;
    let sig = &input.sig;
    let block = &input.block;
    let fn_name = &sig.ident;
    let fn_name_str = fn_name.to_string();

    let op_str = op
        .map(|lit| lit.value())
        .unwrap_or_else(|| fn_name_str.clone());

    let effect_call = if fields.is_empty() {
        quote! {
            vtr::effect!(#kind, #op_str);
        }
    } else {
        let field_tokens: Vec<_> = fields
            .iter()
            .map(|(k, v)| quote! { #k = #v })
            .collect();
        quote! {
            vtr::effect!(#kind, #op_str, #(#field_tokens),*);
        }
    };

    Ok(quote! {
        #(#attrs)*
        #vis #sig {
            #effect_call
            #block
        }
    })
}

/// Log errors when a function returns Result::Err
///
/// Automatically emits a trace_error! when the function returns an Err variant.
///
/// # Example
///
/// ```ignore
/// #[vtr::trace_errors]
/// fn parse_config(path: &str) -> Result<Config, Error> {
///     // If Err is returned, emits: ✗ parse_config failed: <error>
///     let content = fs::read_to_string(path)?;
///     serde_json::from_str(&content).map_err(Into::into)
/// }
///
/// #[vtr::trace_errors]
/// async fn fetch_data(url: &str) -> Result<Data, reqwest::Error> {
///     // Works with async too
///     reqwest::get(url).await?.json().await
/// }
/// ```
#[proc_macro_attribute]
pub fn trace_errors(attr: TokenStream, item: TokenStream) -> TokenStream {
    let _ = attr; // No arguments for now
    let input = parse_macro_input!(item as ItemFn);

    expand_trace_errors(input)
        .unwrap_or_else(|e| e.to_compile_error())
        .into()
}

fn expand_trace_errors(input: ItemFn) -> syn::Result<TokenStream2> {
    let attrs = &input.attrs;
    let vis = &input.vis;
    let sig = &input.sig;
    let block = &input.block;
    let fn_name = &sig.ident;
    let fn_name_str = fn_name.to_string();

    // Check if async
    let is_async = sig.asyncness.is_some();

    // Check if returns Result
    let returns_result = matches!(&sig.output, ReturnType::Type(_, ty)
        if ty.to_token_stream().to_string().contains("Result"));

    if !returns_result {
        return Err(syn::Error::new_spanned(
            &sig.output,
            "#[vtr::trace_errors] requires function to return Result<T, E>",
        ));
    }

    let error_msg = format!("{} failed", fn_name_str);

    // For async functions, we need to wrap the entire async block
    let expanded = if is_async {
        quote! {
            #(#attrs)*
            #vis #sig {
                let __vtr_result = async move #block.await;
                if let Err(ref __vtr_err) = __vtr_result {
                    vtr::trace_error!(#error_msg, error = %__vtr_err);
                }
                __vtr_result
            }
        }
    } else {
        quote! {
            #(#attrs)*
            #vis #sig {
                let __vtr_result = (|| #block)();
                if let Err(ref __vtr_err) = __vtr_result {
                    vtr::trace_error!(#error_msg, error = %__vtr_err);
                }
                __vtr_result
            }
        }
    };

    Ok(expanded)
}

/// Full instrumentation: entry, exit, timing, and optional argument logging
///
/// Similar to tracing::instrument but integrated with VTR's semantic system.
///
/// # Example
///
/// ```ignore
/// #[vtr::instrument]
/// fn process_request(req: Request) -> Response {
///     // Emits on entry: → process_request
///     // Emits on exit:  ← process_request (took 45ms)
///     compute(req)
/// }
///
/// #[vtr::instrument(skip(password))]
/// fn authenticate(user: &str, password: &str) -> Result<Token, Error> {
///     // password value not logged
/// }
///
/// #[vtr::instrument(name = "handle_http")]
/// fn handle(req: Request) -> Response {
///     // Emits: → handle_http (instead of → handle)
/// }
/// ```
#[proc_macro_attribute]
pub fn instrument(attr: TokenStream, item: TokenStream) -> TokenStream {
    let args = parse_macro_input!(attr as InstrumentArgs);
    let input = parse_macro_input!(item as ItemFn);

    expand_instrument(args, input)
        .unwrap_or_else(|e| e.to_compile_error())
        .into()
}

#[derive(Default)]
struct InstrumentArgs {
    name: Option<syn::LitStr>,
    skip: Vec<syn::Ident>,
    fields: Vec<(syn::Ident, syn::Expr)>,
}

impl syn::parse::Parse for InstrumentArgs {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        let mut args = InstrumentArgs::default();

        while !input.is_empty() {
            let key: syn::Ident = input.parse()?;
            input.parse::<syn::Token![=]>()?;

            match key.to_string().as_str() {
                "name" => {
                    args.name = Some(input.parse()?);
                }
                "skip" => {
                    let content;
                    syn::parenthesized!(content in input);
                    let idents = content.parse_terminated(syn::Ident::parse, syn::Token![,])?;
                    args.skip = idents.into_iter().collect();
                }
                _ => {
                    let value: syn::Expr = input.parse()?;
                    args.fields.push((key, value));
                }
            }

            if !input.is_empty() {
                input.parse::<syn::Token![,]>()?;
            }
        }

        Ok(args)
    }
}

fn expand_instrument(args: InstrumentArgs, input: ItemFn) -> syn::Result<TokenStream2> {
    let InstrumentArgs {
        name,
        skip,
        fields,
    } = args;

    let attrs = &input.attrs;
    let vis = &input.vis;
    let sig = &input.sig;
    let block = &input.block;
    let fn_name = &sig.ident;
    let fn_name_str = name
        .map(|lit| lit.value())
        .unwrap_or_else(|| fn_name.to_string());

    let is_async = sig.asyncness.is_some();

    // Build field logging for parameters (excluding skipped ones)
    let param_fields: Vec<TokenStream2> = sig
        .inputs
        .iter()
        .filter_map(|arg| {
            if let syn::FnArg::Typed(pat_type) = arg {
                if let syn::Pat::Ident(pat_ident) = pat_type.pat.as_ref() {
                    let ident = &pat_ident.ident;
                    // Skip 'self' and explicitly skipped params
                    if ident != "self" && !skip.iter().any(|s| s == ident) {
                        return Some(quote! { #ident = ?#ident });
                    }
                }
            }
            None
        })
        .collect();

    // Additional fields from attribute
    let extra_fields: Vec<TokenStream2> = fields
        .iter()
        .map(|(k, v)| quote! { #k = #v })
        .collect();

    let all_fields: Vec<&TokenStream2> = param_fields.iter().chain(extra_fields.iter()).collect();

    // Create a proper tracing span for nesting support.
    // The span provides depth context; entry/exit events show timing.
    // Uses debug level so traces are suppressed unless RUST_LOG=debug.
    let span_create = if all_fields.is_empty() {
        quote! {
            let __vtr_span = tracing::debug_span!(
                target: "vtr::instrument",
                #fn_name_str
            );
        }
    } else {
        quote! {
            let __vtr_span = tracing::debug_span!(
                target: "vtr::instrument",
                #fn_name_str,
                #(#all_fields),*
            );
        }
    };

    let entry_log = quote! {
        tracing::debug!(
            target: "vtr::instrument",
            vtr_kind = "scope_enter",
            "→ {}", #fn_name_str
        );
    };

    let exit_log = quote! {
        tracing::debug!(
            target: "vtr::instrument",
            vtr_kind = "scope_exit",
            duration_ms = __vtr_elapsed.as_millis() as u64,
            "← {} ({:?})", #fn_name_str, __vtr_elapsed
        );
    };

    // Use span.in_scope() for sync, span.instrument() for async
    // This ensures proper nesting and depth calculation
    let expanded = if is_async {
        quote! {
            #(#attrs)*
            #vis #sig {
                use tracing::Instrument;
                #span_create
                async move {
                    #entry_log
                    let __vtr_start = std::time::Instant::now();
                    let __vtr_result = async move #block.await;
                    let __vtr_elapsed = __vtr_start.elapsed();
                    #exit_log
                    __vtr_result
                }.instrument(__vtr_span).await
            }
        }
    } else {
        quote! {
            #(#attrs)*
            #vis #sig {
                #span_create
                let __vtr_guard = __vtr_span.enter();
                #entry_log
                let __vtr_start = std::time::Instant::now();
                let __vtr_result = (|| #block)();
                let __vtr_elapsed = __vtr_start.elapsed();
                #exit_log
                drop(__vtr_guard);
                __vtr_result
            }
        }
    };

    Ok(expanded)
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// TIER 2: STRUCTURAL INSTRUMENTATION
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

/// Instrument all control flow decisions (if/match) in a function
///
/// Injects `vtr::decision!()` at every branch point, showing WHY paths were taken.
/// This transforms noisy "what happened" logs into explanatory "why it happened" traces.
///
/// # Example
///
/// ```ignore
/// #[vtr::branches]
/// fn authorize(role: &str) -> bool {
///     if role == "admin" { true }
///     else { false }
/// }
/// ```
///
/// **Generates** (conceptually):
/// ```ignore
/// fn authorize(role: &str) -> bool {
///     if role == "admin" {
///         vtr::decision!("authorize", condition = "role == \"admin\"", chose = "then");
///         true
///     } else {
///         vtr::decision!("authorize", condition = "role == \"admin\"", chose = "else");
///         false
///     }
/// }
/// ```
///
/// # Output
///
/// ```text
/// 10:30:00 → authorize role="admin"
/// 10:30:00   ? decision: authorize condition="role == \"admin\"" chose="then"
/// 10:30:00 ← authorize result=true
/// ```
///
/// # Match expressions
///
/// Match arms are also instrumented with the arm pattern shown:
///
/// ```ignore
/// #[vtr::branches]
/// fn handle(msg: Message) -> Action {
///     match msg {
///         Message::Start => Action::Begin,
///         Message::Stop => Action::End,
///         _ => Action::Ignore,
///     }
/// }
/// ```
///
/// **Traces**:
/// ```text
/// ? decision: handle match="msg" arm="Message::Start"
/// ```
#[proc_macro_attribute]
pub fn branches(attr: TokenStream, item: TokenStream) -> TokenStream {
    let args = parse_macro_input!(attr as BranchesArgs);
    let input = parse_macro_input!(item as ItemFn);

    expand_branches(args, input)
        .unwrap_or_else(|e| e.to_compile_error())
        .into()
}

/// Arguments for #[vtr::branches]
#[derive(Default)]
struct BranchesArgs {
    /// Optional name override (defaults to function name)
    name: Option<syn::LitStr>,
}

impl syn::parse::Parse for BranchesArgs {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        let mut args = BranchesArgs::default();

        if !input.is_empty() {
            // First positional arg is the name
            if input.peek(syn::LitStr) {
                args.name = Some(input.parse()?);
            } else {
                // Or keyword args
                while !input.is_empty() {
                    let key: syn::Ident = input.parse()?;
                    input.parse::<syn::Token![=]>()?;

                    if key == "name" {
                        args.name = Some(input.parse()?);
                    } else {
                        return Err(syn::Error::new(key.span(), "unknown argument"));
                    }

                    if !input.is_empty() {
                        input.parse::<syn::Token![,]>()?;
                    }
                }
            }
        }

        Ok(args)
    }
}

fn expand_branches(args: BranchesArgs, input: ItemFn) -> syn::Result<TokenStream2> {
    let attrs = &input.attrs;
    let vis = &input.vis;
    let sig = &input.sig;
    let fn_name = &sig.ident;
    let fn_name_str = args
        .name
        .map(|lit| lit.value())
        .unwrap_or_else(|| fn_name.to_string());

    // Transform the block recursively
    let instrumented_block = instrument_block(&input.block, &fn_name_str);

    Ok(quote! {
        #(#attrs)*
        #vis #sig
        #instrumented_block
    })
}

/// Recursively instrument a block, transforming all control flow expressions
fn instrument_block(block: &syn::Block, fn_name: &str) -> syn::Block {
    let stmts: Vec<syn::Stmt> = block
        .stmts
        .iter()
        .map(|stmt| instrument_stmt(stmt, fn_name))
        .collect();

    syn::Block {
        brace_token: block.brace_token,
        stmts,
    }
}

/// Instrument a single statement
fn instrument_stmt(stmt: &syn::Stmt, fn_name: &str) -> syn::Stmt {
    match stmt {
        syn::Stmt::Expr(expr, semi) => {
            let instrumented = instrument_expr(expr, fn_name);
            syn::Stmt::Expr(instrumented, *semi)
        }
        syn::Stmt::Local(local) => {
            // Instrument the init expression if present
            let new_local = syn::Local {
                attrs: local.attrs.clone(),
                let_token: local.let_token,
                pat: local.pat.clone(),
                init: local.init.as_ref().map(|init| syn::LocalInit {
                    eq_token: init.eq_token,
                    expr: Box::new(instrument_expr(&init.expr, fn_name)),
                    diverge: init.diverge.as_ref().map(|(else_token, expr)| {
                        (*else_token, Box::new(instrument_expr(expr, fn_name)))
                    }),
                }),
                semi_token: local.semi_token,
            };
            syn::Stmt::Local(new_local)
        }
        // Items and macros pass through unchanged
        _ => stmt.clone(),
    }
}

/// Instrument an expression, recursively handling control flow
fn instrument_expr(expr: &syn::Expr, fn_name: &str) -> syn::Expr {
    match expr {
        // Primary targets: if and match
        syn::Expr::If(expr_if) => {
            syn::Expr::If(instrument_if(expr_if, fn_name))
        }
        syn::Expr::Match(expr_match) => {
            syn::Expr::Match(instrument_match(expr_match, fn_name))
        }

        // Recurse into blocks
        syn::Expr::Block(expr_block) => {
            syn::Expr::Block(syn::ExprBlock {
                attrs: expr_block.attrs.clone(),
                label: expr_block.label.clone(),
                block: instrument_block(&expr_block.block, fn_name),
            })
        }

        // Recurse into loops
        syn::Expr::Loop(expr_loop) => {
            syn::Expr::Loop(syn::ExprLoop {
                attrs: expr_loop.attrs.clone(),
                label: expr_loop.label.clone(),
                loop_token: expr_loop.loop_token,
                body: instrument_block(&expr_loop.body, fn_name),
            })
        }
        syn::Expr::While(expr_while) => {
            syn::Expr::While(syn::ExprWhile {
                attrs: expr_while.attrs.clone(),
                label: expr_while.label.clone(),
                while_token: expr_while.while_token,
                cond: Box::new(instrument_expr(&expr_while.cond, fn_name)),
                body: instrument_block(&expr_while.body, fn_name),
            })
        }
        syn::Expr::ForLoop(expr_for) => {
            syn::Expr::ForLoop(syn::ExprForLoop {
                attrs: expr_for.attrs.clone(),
                label: expr_for.label.clone(),
                for_token: expr_for.for_token,
                pat: expr_for.pat.clone(),
                in_token: expr_for.in_token,
                expr: Box::new(instrument_expr(&expr_for.expr, fn_name)),
                body: instrument_block(&expr_for.body, fn_name),
            })
        }

        // Recurse into closures
        syn::Expr::Closure(expr_closure) => {
            syn::Expr::Closure(syn::ExprClosure {
                attrs: expr_closure.attrs.clone(),
                lifetimes: expr_closure.lifetimes.clone(),
                constness: expr_closure.constness,
                movability: expr_closure.movability,
                asyncness: expr_closure.asyncness,
                capture: expr_closure.capture,
                or1_token: expr_closure.or1_token,
                inputs: expr_closure.inputs.clone(),
                or2_token: expr_closure.or2_token,
                output: expr_closure.output.clone(),
                body: Box::new(instrument_expr(&expr_closure.body, fn_name)),
            })
        }

        // Recurse into async blocks
        syn::Expr::Async(expr_async) => {
            syn::Expr::Async(syn::ExprAsync {
                attrs: expr_async.attrs.clone(),
                async_token: expr_async.async_token,
                capture: expr_async.capture,
                block: instrument_block(&expr_async.block, fn_name),
            })
        }

        // Recurse into unsafe blocks
        syn::Expr::Unsafe(expr_unsafe) => {
            syn::Expr::Unsafe(syn::ExprUnsafe {
                attrs: expr_unsafe.attrs.clone(),
                unsafe_token: expr_unsafe.unsafe_token,
                block: instrument_block(&expr_unsafe.block, fn_name),
            })
        }

        // Recurse into try blocks
        syn::Expr::TryBlock(expr_try) => {
            syn::Expr::TryBlock(syn::ExprTryBlock {
                attrs: expr_try.attrs.clone(),
                try_token: expr_try.try_token,
                block: instrument_block(&expr_try.block, fn_name),
            })
        }

        // Other expressions pass through unchanged
        _ => expr.clone(),
    }
}

/// Check if a condition string is tracing-internal (from expanded tracing macros)
///
/// When `#[vtr::branches]` is placed after `#[instrument]`, it sees the expanded
/// tracing macro code which contains internal conditionals like `tracing::level_enabled!`.
/// We skip instrumenting these to avoid noise.
///
/// This makes attribute ordering irrelevant - `#[vtr::branches]` works correctly
/// whether placed before or after `#[instrument]`.
fn is_tracing_internal(cond_str: &str) -> bool {
    // Patterns from expanded tracing/tracing-subscriber macros
    cond_str.contains("tracing :: level_enabled")
        || cond_str.contains("tracing :: if_log_enabled")
        || cond_str.contains("tracing::level_enabled")
        || cond_str.contains("tracing::if_log_enabled")
        || cond_str.contains(":: tracing :: Level ::")
        || cond_str.contains("__tracing_")  // internal tracing identifiers
}

/// Instrument an if expression with decision! calls in each branch
fn instrument_if(expr_if: &syn::ExprIf, fn_name: &str) -> syn::ExprIf {
    // Convert condition to string for logging
    let cond = &expr_if.cond;
    let cond_str = quote!(#cond).to_string();
    // Clean up the string (remove excessive whitespace)
    let cond_str = cond_str
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");

    // Skip tracing-internal conditionals (from expanded #[instrument] macros)
    // Still recurse into branches to catch user code nested inside
    if is_tracing_internal(&cond_str) {
        return syn::ExprIf {
            attrs: expr_if.attrs.clone(),
            if_token: expr_if.if_token,
            cond: Box::new(instrument_expr(&expr_if.cond, fn_name)),
            then_branch: instrument_block(&expr_if.then_branch, fn_name),
            else_branch: expr_if.else_branch.as_ref().map(|(else_token, else_expr)| {
                (*else_token, Box::new(instrument_expr(else_expr, fn_name)))
            }),
        };
    }

    // Instrument the then branch
    let then_decision = quote! {
        vtr::decision!(#fn_name, condition = #cond_str, chose = "then");
    };
    let mut then_stmts = vec![syn::parse_quote!(#then_decision)];
    for stmt in &expr_if.then_branch.stmts {
        then_stmts.push(instrument_stmt(stmt, fn_name));
    }
    let instrumented_then = syn::Block {
        brace_token: expr_if.then_branch.brace_token,
        stmts: then_stmts,
    };

    // Instrument the else branch if present
    let instrumented_else = expr_if.else_branch.as_ref().map(|(else_token, else_expr)| {
        let instrumented_else_expr: syn::Expr = match else_expr.as_ref() {
            // else if ...
            syn::Expr::If(else_if) => {
                syn::Expr::If(instrument_if(else_if, fn_name))
            }
            // else { ... }
            syn::Expr::Block(else_block) => {
                let else_decision = quote! {
                    vtr::decision!(#fn_name, condition = #cond_str, chose = "else");
                };
                let mut else_stmts = vec![syn::parse_quote!(#else_decision)];
                for stmt in &else_block.block.stmts {
                    else_stmts.push(instrument_stmt(stmt, fn_name));
                }
                syn::Expr::Block(syn::ExprBlock {
                    attrs: else_block.attrs.clone(),
                    label: else_block.label.clone(),
                    block: syn::Block {
                        brace_token: else_block.block.brace_token,
                        stmts: else_stmts,
                    },
                })
            }
            // Other (shouldn't happen in valid Rust)
            other => instrument_expr(other, fn_name),
        };
        (*else_token, Box::new(instrumented_else_expr))
    });

    syn::ExprIf {
        attrs: expr_if.attrs.clone(),
        if_token: expr_if.if_token,
        cond: Box::new(instrument_expr(&expr_if.cond, fn_name)),
        then_branch: instrumented_then,
        else_branch: instrumented_else,
    }
}

/// Instrument a match expression with decision! calls in each arm
fn instrument_match(expr_match: &syn::ExprMatch, fn_name: &str) -> syn::ExprMatch {
    // Get the match expression as string
    let match_expr = &expr_match.expr;
    let match_expr_str = quote!(#match_expr).to_string();
    let match_expr_str = match_expr_str
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");

    // Build the condition string: "match <expr>"
    let cond_str = format!("match {}", match_expr_str);

    // Instrument each arm
    let instrumented_arms: Vec<syn::Arm> = expr_match
        .arms
        .iter()
        .map(|arm| {
            // Get the pattern as string (this becomes the "chose" value)
            let pat = &arm.pat;
            let pat_str = quote!(#pat).to_string();
            let pat_str = pat_str.split_whitespace().collect::<Vec<_>>().join(" ");

            // Create the decision call using condition/chose format
            let decision = quote! {
                vtr::decision!(#fn_name, condition = #cond_str, chose = #pat_str);
            };

            // Wrap body in block with decision
            let instrumented_body = match &*arm.body {
                syn::Expr::Block(block) => {
                    let mut stmts = vec![syn::parse_quote!(#decision)];
                    for stmt in &block.block.stmts {
                        stmts.push(instrument_stmt(stmt, fn_name));
                    }
                    Box::new(syn::Expr::Block(syn::ExprBlock {
                        attrs: block.attrs.clone(),
                        label: block.label.clone(),
                        block: syn::Block {
                            brace_token: block.block.brace_token,
                            stmts,
                        },
                    }))
                }
                other => {
                    let instrumented = instrument_expr(other, fn_name);
                    Box::new(syn::parse_quote!({
                        #decision
                        #instrumented
                    }))
                }
            };

            syn::Arm {
                attrs: arm.attrs.clone(),
                pat: arm.pat.clone(),
                guard: arm.guard.as_ref().map(|(if_token, guard_expr)| {
                    (*if_token, Box::new(instrument_expr(guard_expr, fn_name)))
                }),
                fat_arrow_token: arm.fat_arrow_token,
                body: instrumented_body,
                comma: arm.comma,
            }
        })
        .collect();

    syn::ExprMatch {
        attrs: expr_match.attrs.clone(),
        match_token: expr_match.match_token,
        expr: Box::new(instrument_expr(&expr_match.expr, fn_name)),
        brace_token: expr_match.brace_token,
        arms: instrumented_arms,
    }
}

/// Detect and log state transitions on observed fields
///
/// Captures the observed field at function entry, compares at exit, and emits
/// `vtr::state!()` if the value changed.
///
/// # Example
///
/// ```ignore
/// #[vtr::state_machine("connection", observe = "self.state")]
/// fn process(&mut self) {
///     self.state = State::Connected;
/// }
/// ```
///
/// **Generates** (conceptually):
/// ```ignore
/// fn process(&mut self) {
///     let __vtr_state_before = self.state.clone();
///     { /* original body */ }
///     if self.state != __vtr_state_before {
///         vtr::state!("connection", format!("{:?}", __vtr_state_before) => format!("{:?}", self.state));
///     }
/// }
/// ```
///
/// # Requirements
///
/// The observed field must implement `Clone + PartialEq + Debug`.
///
/// # Output
///
/// ```text
/// 10:30:00 → process
/// 10:30:00   ◆ state: connection Disconnected → Connected
/// 10:30:00 ← process
/// ```
#[proc_macro_attribute]
pub fn state_machine(attr: TokenStream, item: TokenStream) -> TokenStream {
    let args = parse_macro_input!(attr as StateMachineArgs);
    let input = parse_macro_input!(item as ItemFn);

    expand_state_machine(args, input)
        .unwrap_or_else(|e| e.to_compile_error())
        .into()
}

/// Arguments for #[vtr::state_machine("name", observe = "self.field")]
struct StateMachineArgs {
    name: syn::LitStr,
    observe: syn::LitStr,
}

impl syn::parse::Parse for StateMachineArgs {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        let name: syn::LitStr = input.parse()?;
        input.parse::<syn::Token![,]>()?;

        let key: syn::Ident = input.parse()?;
        if key != "observe" {
            return Err(syn::Error::new(key.span(), "expected `observe`"));
        }
        input.parse::<syn::Token![=]>()?;
        let observe: syn::LitStr = input.parse()?;

        Ok(StateMachineArgs { name, observe })
    }
}

fn expand_state_machine(args: StateMachineArgs, input: ItemFn) -> syn::Result<TokenStream2> {
    let StateMachineArgs { name, observe } = args;

    let attrs = &input.attrs;
    let vis = &input.vis;
    let sig = &input.sig;
    let block = &input.block;

    // Parse the observe field expression
    let observe_str = observe.value();
    let observe_expr: syn::Expr = syn::parse_str(&observe_str).map_err(|e| {
        syn::Error::new(observe.span(), format!("invalid expression: {}", e))
    })?;

    let is_async = sig.asyncness.is_some();

    let expanded = if is_async {
        quote! {
            #(#attrs)*
            #vis #sig {
                let __vtr_state_before = (#observe_expr).clone();
                let __vtr_result = async move #block.await;
                if #observe_expr != __vtr_state_before {
                    vtr::state!(
                        #name,
                        format!("{:?}", __vtr_state_before) => format!("{:?}", #observe_expr)
                    );
                }
                __vtr_result
            }
        }
    } else {
        quote! {
            #(#attrs)*
            #vis #sig {
                let __vtr_state_before = (#observe_expr).clone();
                let __vtr_result = (|| #block)();
                if #observe_expr != __vtr_state_before {
                    vtr::state!(
                        #name,
                        format!("{:?}", __vtr_state_before) => format!("{:?}", #observe_expr)
                    );
                }
                __vtr_result
            }
        }
    };

    Ok(expanded)
}

/// Track async function lifecycle (spawn, completion, duration)
///
/// Emits traces when an async function starts and completes, including
/// total wall-clock duration. Useful for tracking long-running async operations.
///
/// # Example
///
/// ```ignore
/// #[vtr::async_lifecycle]
/// async fn fetch_data(url: &str) -> Result<Data, Error> {
///     // Emits on call: ⚡ async_spawn fetch_data url="..."
///     let response = client.get(url).await?;
///     let data = response.json().await?;
///     Ok(data)
///     // Emits on return: ⚡ async_complete fetch_data duration=1234ms result="Ok"
/// }
/// ```
///
/// # Output
///
/// ```text
/// 10:30:00 ⚡ async_spawn: fetch_data url="https://api.example.com"
/// 10:30:01 ⚡ async_complete: fetch_data duration=1234ms result="Ok"
/// ```
///
/// # With custom name
///
/// ```ignore
/// #[vtr::async_lifecycle("data_fetcher")]
/// async fn fetch(url: &str) -> Data { ... }
/// ```
#[proc_macro_attribute]
pub fn async_lifecycle(attr: TokenStream, item: TokenStream) -> TokenStream {
    let args = parse_macro_input!(attr as AsyncLifecycleArgs);
    let input = parse_macro_input!(item as ItemFn);

    expand_async_lifecycle(args, input)
        .unwrap_or_else(|e| e.to_compile_error())
        .into()
}

/// Arguments for #[vtr::async_lifecycle]
#[derive(Default)]
struct AsyncLifecycleArgs {
    name: Option<syn::LitStr>,
}

impl syn::parse::Parse for AsyncLifecycleArgs {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        let mut args = AsyncLifecycleArgs::default();

        if !input.is_empty() {
            args.name = Some(input.parse()?);
        }

        Ok(args)
    }
}

fn expand_async_lifecycle(args: AsyncLifecycleArgs, input: ItemFn) -> syn::Result<TokenStream2> {
    let attrs = &input.attrs;
    let vis = &input.vis;
    let sig = &input.sig;
    let block = &input.block;
    let fn_name = &sig.ident;
    let fn_name_str = args
        .name
        .map(|lit| lit.value())
        .unwrap_or_else(|| fn_name.to_string());

    // Ensure this is an async function
    if sig.asyncness.is_none() {
        return Err(syn::Error::new_spanned(
            sig,
            "#[vtr::async_lifecycle] can only be applied to async functions",
        ));
    }

    // Build parameter logging (skip self)
    let param_fields: Vec<TokenStream2> = sig
        .inputs
        .iter()
        .filter_map(|arg| {
            if let syn::FnArg::Typed(pat_type) = arg {
                if let syn::Pat::Ident(pat_ident) = pat_type.pat.as_ref() {
                    let ident = &pat_ident.ident;
                    if ident != "self" {
                        return Some(quote! { #ident = ?#ident });
                    }
                }
            }
            None
        })
        .collect();

    // Check if returns Result
    let returns_result = matches!(&sig.output, ReturnType::Type(_, ty)
        if ty.to_token_stream().to_string().contains("Result"));

    let spawn_log = if param_fields.is_empty() {
        quote! {
            tracing::info!(
                target: "vtr::async",
                vtr_kind = "async_spawn",
                name = #fn_name_str,
                "⚡ async_spawn: {}", #fn_name_str
            );
        }
    } else {
        quote! {
            tracing::info!(
                target: "vtr::async",
                vtr_kind = "async_spawn",
                name = #fn_name_str,
                #(#param_fields,)*
                "⚡ async_spawn: {}", #fn_name_str
            );
        }
    };

    let complete_log = if returns_result {
        quote! {
            let __vtr_result_str = if __vtr_result.is_ok() { "Ok" } else { "Err" };
            tracing::info!(
                target: "vtr::async",
                vtr_kind = "async_complete",
                name = #fn_name_str,
                duration_ms = __vtr_elapsed.as_millis() as u64,
                result = __vtr_result_str,
                "⚡ async_complete: {} duration={:?} result={}", #fn_name_str, __vtr_elapsed, __vtr_result_str
            );
        }
    } else {
        quote! {
            tracing::info!(
                target: "vtr::async",
                vtr_kind = "async_complete",
                name = #fn_name_str,
                duration_ms = __vtr_elapsed.as_millis() as u64,
                "⚡ async_complete: {} duration={:?}", #fn_name_str, __vtr_elapsed
            );
        }
    };

    let expanded = quote! {
        #(#attrs)*
        #vis #sig {
            #spawn_log
            let __vtr_start = std::time::Instant::now();
            let __vtr_result = async move #block.await;
            let __vtr_elapsed = __vtr_start.elapsed();
            #complete_log
            __vtr_result
        }
    };

    Ok(expanded)
}

/// Track resource acquisition and release
///
/// Emits traces when entering (acquire) and exiting (release) a function.
/// Useful for tracking resource lifecycle like connections, locks, file handles.
///
/// # Example
///
/// ```ignore
/// #[vtr::resource("db_connection")]
/// fn with_connection<F, R>(&self, f: F) -> R
/// where
///     F: FnOnce(&Connection) -> R,
/// {
///     // Emits: ! resource::acquire db_connection
///     let conn = self.pool.get();
///     let result = f(&conn);
///     // Emits: ! resource::release db_connection duration=...
///     result
/// }
/// ```
///
/// # Output
///
/// ```text
/// 10:30:00 ! resource::acquire db_connection
/// 10:30:01 ! resource::release db_connection duration=1234ms
/// ```
///
/// # Async functions
///
/// Works with async functions too:
///
/// ```ignore
/// #[vtr::resource("http_client")]
/// async fn with_client(&self) -> Response {
///     // acquire logged on entry, release on completion
/// }
/// ```
#[proc_macro_attribute]
pub fn resource(attr: TokenStream, item: TokenStream) -> TokenStream {
    let args = parse_macro_input!(attr as ResourceArgs);
    let input = parse_macro_input!(item as ItemFn);

    expand_resource(args, input)
        .unwrap_or_else(|e| e.to_compile_error())
        .into()
}

/// Arguments for #[vtr::resource("name")]
struct ResourceArgs {
    name: syn::LitStr,
}

impl syn::parse::Parse for ResourceArgs {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        let name: syn::LitStr = input.parse()?;
        Ok(ResourceArgs { name })
    }
}

fn expand_resource(args: ResourceArgs, input: ItemFn) -> syn::Result<TokenStream2> {
    let ResourceArgs { name } = args;

    let attrs = &input.attrs;
    let vis = &input.vis;
    let sig = &input.sig;
    let block = &input.block;
    let fn_name = &sig.ident;
    let fn_name_str = fn_name.to_string();

    let is_async = sig.asyncness.is_some();

    let acquire_log = quote! {
        tracing::info!(
            target: "vtr::resource",
            vtr_kind = "resource_acquire",
            resource = #name,
            function = #fn_name_str,
            "! resource::acquire {} ({})", #name, #fn_name_str
        );
    };

    let release_log = quote! {
        tracing::info!(
            target: "vtr::resource",
            vtr_kind = "resource_release",
            resource = #name,
            function = #fn_name_str,
            duration_ms = __vtr_elapsed.as_millis() as u64,
            "! resource::release {} duration={:?}", #name, __vtr_elapsed
        );
    };

    let expanded = if is_async {
        quote! {
            #(#attrs)*
            #vis #sig {
                #acquire_log
                let __vtr_start = std::time::Instant::now();
                let __vtr_result = async move #block.await;
                let __vtr_elapsed = __vtr_start.elapsed();
                #release_log
                __vtr_result
            }
        }
    } else {
        quote! {
            #(#attrs)*
            #vis #sig {
                #acquire_log
                let __vtr_start = std::time::Instant::now();
                let __vtr_result = (|| #block)();
                let __vtr_elapsed = __vtr_start.elapsed();
                #release_log
                __vtr_result
            }
        }
    };

    Ok(expanded)
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// TIER 3: STROBOSCOPE (feature-gated - EXPENSIVE)
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

/// Total execution capture - the stroboscope debugger for LLMs
///
/// **FEATURE GATED**: Requires `stroboscope` feature in vtr-macros.
/// Enable with:
/// ```toml
/// [dependencies]
/// vtr = { version = "...", features = ["stroboscope"] }
/// ```
///
/// Instruments a function to capture every significant execution event:
/// - Function entry with parameter values
/// - Every let binding with name and value
/// - Every if/match condition result (the actual boolean/pattern)
/// - Function exit with return value
///
/// This creates traces detailed enough that an AI agent can "see the code executing"
/// rather than reading static source + separate logs.
///
/// # Warning
///
/// This attribute has **massive overhead** (100x+). Use only for:
/// - Debugging specific functions
/// - AI-assisted debugging sessions
/// - Test corpus generation
///
/// All captured values must implement `Debug`. The attribute will generate
/// compile errors for non-Debug types.
///
/// # Example
///
/// ```ignore
/// #[vtr::stroboscope]
/// fn calculate(x: i32, y: i32) -> i32 {
///     let sum = x + y;
///     if sum > 100 {
///         sum
///     } else {
///         sum * 2
///     }
/// }
/// ```
///
/// # Output
///
/// ```text
/// 10:30:00 ⦿ ENTER calculate(x: i32 = 5, y: i32 = 3) -> i32
/// 10:30:00   ⦿ BIND sum ← 8
/// 10:30:00   ⦿ EVAL sum > 100 = false
/// 10:30:00   ⦿ BRANCH else
/// 10:30:00   ⦿ EVAL sum * 2 = 16
/// 10:30:00 ⦿ EXIT calculate → 16
/// ```
///
/// # Reconstruction
///
/// The trace contains enough information to reconstruct the code's structure
/// (though not formatting or comments). See docs/stroboscope_vision.md for details.
#[cfg(feature = "stroboscope")]
#[proc_macro_attribute]
pub fn stroboscope(attr: TokenStream, item: TokenStream) -> TokenStream {
    let args = parse_macro_input!(attr as StroboscopeArgs);
    let input = parse_macro_input!(item as ItemFn);

    expand_stroboscope(args, input)
        .unwrap_or_else(|e| e.to_compile_error())
        .into()
}

/// Arguments for #[vtr::stroboscope]
#[cfg(feature = "stroboscope")]
#[derive(Default)]
struct StroboscopeArgs {
    /// Optional custom name
    name: Option<syn::LitStr>,
    /// Skip certain variables from logging (e.g., large structs)
    skip: Vec<syn::Ident>,
}

#[cfg(feature = "stroboscope")]
impl syn::parse::Parse for StroboscopeArgs {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        let mut args = StroboscopeArgs::default();

        while !input.is_empty() {
            if input.peek(syn::LitStr) {
                args.name = Some(input.parse()?);
            } else {
                let key: syn::Ident = input.parse()?;
                input.parse::<syn::Token![=]>()?;

                if key == "name" {
                    args.name = Some(input.parse()?);
                } else if key == "skip" {
                    let content;
                    syn::parenthesized!(content in input);
                    let idents = content.parse_terminated(syn::Ident::parse, syn::Token![,])?;
                    args.skip = idents.into_iter().collect();
                }
            }

            if !input.is_empty() {
                let _ = input.parse::<syn::Token![,]>();
            }
        }

        Ok(args)
    }
}

#[cfg(feature = "stroboscope")]
fn expand_stroboscope(args: StroboscopeArgs, input: ItemFn) -> syn::Result<TokenStream2> {
    let attrs = &input.attrs;
    let vis = &input.vis;
    let sig = &input.sig;
    let fn_name = &sig.ident;
    let fn_name_str = args
        .name
        .map(|lit| lit.value())
        .unwrap_or_else(|| fn_name.to_string());

    let is_async = sig.asyncness.is_some();

    // Build parameter signature string for entry log
    let param_sig: Vec<String> = sig
        .inputs
        .iter()
        .filter_map(|arg| {
            match arg {
                syn::FnArg::Receiver(_) => Some("self".to_string()),
                syn::FnArg::Typed(pat_type) => {
                    if let syn::Pat::Ident(pat_ident) = pat_type.pat.as_ref() {
                        let name = pat_ident.ident.to_string();
                        let ty = pat_type.ty.to_token_stream().to_string();
                        Some(format!("{}: {}", name, ty))
                    } else {
                        None
                    }
                }
            }
        })
        .collect();
    let param_sig_str = param_sig.join(", ");

    // Build parameter value logging (skip self and skipped params)
    let param_values: Vec<TokenStream2> = sig
        .inputs
        .iter()
        .filter_map(|arg| {
            if let syn::FnArg::Typed(pat_type) = arg {
                if let syn::Pat::Ident(pat_ident) = pat_type.pat.as_ref() {
                    let ident = &pat_ident.ident;
                    if ident != "self" && !args.skip.iter().any(|s| s == ident) {
                        let name_str = ident.to_string();
                        return Some(quote! {
                            tracing::trace!(
                                target: "vtr::stroboscope",
                                vtr_kind = "strobe_param",
                                param = #name_str,
                                value = ?#ident,
                                "  ⦿ PARAM {} = {:?}", #name_str, #ident
                            );
                        });
                    }
                }
            }
            None
        })
        .collect();

    // Return type string
    let ret_type_str = match &sig.output {
        ReturnType::Default => "()".to_string(),
        ReturnType::Type(_, ty) => ty.to_token_stream().to_string(),
    };

    // Check if returns Result for special handling
    let returns_result = matches!(&sig.output, ReturnType::Type(_, ty)
        if ty.to_token_stream().to_string().contains("Result"));

    // Transform the block to capture let bindings and control flow
    let instrumented_block = strobe_block(&input.block, &fn_name_str, &args.skip);

    // Entry log
    let entry_log = quote! {
        tracing::info!(
            target: "vtr::stroboscope",
            vtr_kind = "strobe_enter",
            function = #fn_name_str,
            "⦿ ENTER {}({}) -> {}", #fn_name_str, #param_sig_str, #ret_type_str
        );
    };

    // Exit log
    let exit_log = if returns_result {
        quote! {
            let __vtr_result_display = if __vtr_strobe_result.is_ok() { "Ok(...)" } else { "Err(...)" };
            tracing::info!(
                target: "vtr::stroboscope",
                vtr_kind = "strobe_exit",
                function = #fn_name_str,
                duration_us = __vtr_elapsed.as_micros() as u64,
                result = __vtr_result_display,
                "⦿ EXIT {} → {} ({:?})", #fn_name_str, __vtr_result_display, __vtr_elapsed
            );
        }
    } else {
        quote! {
            tracing::info!(
                target: "vtr::stroboscope",
                vtr_kind = "strobe_exit",
                function = #fn_name_str,
                duration_us = __vtr_elapsed.as_micros() as u64,
                result = ?__vtr_strobe_result,
                "⦿ EXIT {} → {:?} ({:?})", #fn_name_str, __vtr_strobe_result, __vtr_elapsed
            );
        }
    };

    let expanded = if is_async {
        quote! {
            #(#attrs)*
            #vis #sig {
                #entry_log
                #(#param_values)*
                let __vtr_strobe_start = std::time::Instant::now();
                let __vtr_strobe_result = async move #instrumented_block.await;
                let __vtr_elapsed = __vtr_strobe_start.elapsed();
                #exit_log
                __vtr_strobe_result
            }
        }
    } else {
        quote! {
            #(#attrs)*
            #vis #sig {
                #entry_log
                #(#param_values)*
                let __vtr_strobe_start = std::time::Instant::now();
                let __vtr_strobe_result = (|| #instrumented_block)();
                let __vtr_elapsed = __vtr_strobe_start.elapsed();
                #exit_log
                __vtr_strobe_result
            }
        }
    };

    Ok(expanded)
}

/// Transform a block for stroboscope - capture let bindings and control flow
#[cfg(feature = "stroboscope")]
fn strobe_block(block: &syn::Block, fn_name: &str, skip: &[syn::Ident]) -> syn::Block {
    let stmts: Vec<syn::Stmt> = block
        .stmts
        .iter()
        .flat_map(|stmt| strobe_stmt(stmt, fn_name, skip))
        .collect();

    syn::Block {
        brace_token: block.brace_token,
        stmts,
    }
}

/// Transform a statement for stroboscope
/// Returns Vec because let bindings expand to 2 statements (binding + log)
#[cfg(feature = "stroboscope")]
fn strobe_stmt(stmt: &syn::Stmt, fn_name: &str, skip: &[syn::Ident]) -> Vec<syn::Stmt> {
    match stmt {
        syn::Stmt::Local(local) => {
            strobe_local(local, fn_name, skip)
        }
        syn::Stmt::Expr(expr, semi) => {
            let instrumented = strobe_expr(expr, fn_name, skip);
            vec![syn::Stmt::Expr(instrumented, *semi)]
        }
        _ => vec![stmt.clone()],
    }
}

/// Transform a let binding - capture the bound value
#[cfg(feature = "stroboscope")]
fn strobe_local(local: &syn::Local, fn_name: &str, skip: &[syn::Ident]) -> Vec<syn::Stmt> {
    // Extract variable name(s) from pattern
    let var_names = extract_pat_idents(&local.pat);

    // Check if any should be skipped
    let should_skip = var_names.iter().any(|v| skip.iter().any(|s| s == *v));

    if should_skip || var_names.is_empty() {
        // Just instrument the init expression if present
        let new_local = syn::Local {
            attrs: local.attrs.clone(),
            let_token: local.let_token,
            pat: local.pat.clone(),
            init: local.init.as_ref().map(|init| syn::LocalInit {
                eq_token: init.eq_token,
                expr: Box::new(strobe_expr(&init.expr, fn_name, skip)),
                diverge: init.diverge.as_ref().map(|(else_token, expr)| {
                    (*else_token, Box::new(strobe_expr(expr, fn_name, skip)))
                }),
            }),
            semi_token: local.semi_token,
        };
        return vec![syn::Stmt::Local(new_local)];
    }

    // Instrument the init expression
    let new_local = syn::Local {
        attrs: local.attrs.clone(),
        let_token: local.let_token,
        pat: local.pat.clone(),
        init: local.init.as_ref().map(|init| syn::LocalInit {
            eq_token: init.eq_token,
            expr: Box::new(strobe_expr(&init.expr, fn_name, skip)),
            diverge: init.diverge.as_ref().map(|(else_token, expr)| {
                (*else_token, Box::new(strobe_expr(expr, fn_name, skip)))
            }),
        }),
        semi_token: local.semi_token,
    };

    // Generate logging statements for each bound variable
    let log_stmts: Vec<syn::Stmt> = var_names
        .iter()
        .map(|var| {
            let var_str = var.to_string();
            syn::parse_quote! {
                tracing::trace!(
                    target: "vtr::stroboscope",
                    vtr_kind = "strobe_bind",
                    function = #fn_name,
                    variable = #var_str,
                    value = ?#var,
                    "  ⦿ BIND {} ← {:?}", #var_str, #var
                );
            }
        })
        .collect();

    let mut result = vec![syn::Stmt::Local(new_local)];
    result.extend(log_stmts);
    result
}

/// Extract identifiers from a pattern (handles simple patterns)
#[cfg(feature = "stroboscope")]
fn extract_pat_idents(pat: &syn::Pat) -> Vec<&syn::Ident> {
    match pat {
        syn::Pat::Ident(pat_ident) => vec![&pat_ident.ident],
        syn::Pat::Tuple(pat_tuple) => {
            pat_tuple.elems.iter().flat_map(extract_pat_idents).collect()
        }
        syn::Pat::TupleStruct(pat_ts) => {
            pat_ts.elems.iter().flat_map(extract_pat_idents).collect()
        }
        syn::Pat::Struct(pat_struct) => {
            pat_struct.fields.iter().filter_map(|f| {
                if let syn::Member::Named(ident) = &f.member {
                    Some(ident)
                } else {
                    None
                }
            }).collect()
        }
        _ => vec![],
    }
}

/// Transform an expression for stroboscope
#[cfg(feature = "stroboscope")]
fn strobe_expr(expr: &syn::Expr, fn_name: &str, skip: &[syn::Ident]) -> syn::Expr {
    match expr {
        // If expressions - log the condition result and which branch taken
        syn::Expr::If(expr_if) => {
            syn::Expr::If(strobe_if(expr_if, fn_name, skip))
        }

        // Match expressions - log which arm matched
        syn::Expr::Match(expr_match) => {
            syn::Expr::Match(strobe_match(expr_match, fn_name, skip))
        }

        // Recurse into blocks
        syn::Expr::Block(expr_block) => {
            syn::Expr::Block(syn::ExprBlock {
                attrs: expr_block.attrs.clone(),
                label: expr_block.label.clone(),
                block: strobe_block(&expr_block.block, fn_name, skip),
            })
        }

        // Recurse into loops
        syn::Expr::Loop(expr_loop) => {
            syn::Expr::Loop(syn::ExprLoop {
                attrs: expr_loop.attrs.clone(),
                label: expr_loop.label.clone(),
                loop_token: expr_loop.loop_token,
                body: strobe_block(&expr_loop.body, fn_name, skip),
            })
        }
        syn::Expr::While(expr_while) => {
            syn::Expr::While(syn::ExprWhile {
                attrs: expr_while.attrs.clone(),
                label: expr_while.label.clone(),
                while_token: expr_while.while_token,
                cond: Box::new(strobe_expr(&expr_while.cond, fn_name, skip)),
                body: strobe_block(&expr_while.body, fn_name, skip),
            })
        }
        syn::Expr::ForLoop(expr_for) => {
            syn::Expr::ForLoop(syn::ExprForLoop {
                attrs: expr_for.attrs.clone(),
                label: expr_for.label.clone(),
                for_token: expr_for.for_token,
                pat: expr_for.pat.clone(),
                in_token: expr_for.in_token,
                expr: Box::new(strobe_expr(&expr_for.expr, fn_name, skip)),
                body: strobe_block(&expr_for.body, fn_name, skip),
            })
        }

        // Recurse into closures
        syn::Expr::Closure(expr_closure) => {
            syn::Expr::Closure(syn::ExprClosure {
                attrs: expr_closure.attrs.clone(),
                lifetimes: expr_closure.lifetimes.clone(),
                constness: expr_closure.constness,
                movability: expr_closure.movability,
                asyncness: expr_closure.asyncness,
                capture: expr_closure.capture,
                or1_token: expr_closure.or1_token,
                inputs: expr_closure.inputs.clone(),
                or2_token: expr_closure.or2_token,
                output: expr_closure.output.clone(),
                body: Box::new(strobe_expr(&expr_closure.body, fn_name, skip)),
            })
        }

        // Recurse into async blocks
        syn::Expr::Async(expr_async) => {
            syn::Expr::Async(syn::ExprAsync {
                attrs: expr_async.attrs.clone(),
                async_token: expr_async.async_token,
                capture: expr_async.capture,
                block: strobe_block(&expr_async.block, fn_name, skip),
            })
        }

        // Pass through other expressions unchanged
        _ => expr.clone(),
    }
}

/// Transform an if expression for stroboscope - log condition result
#[cfg(feature = "stroboscope")]
fn strobe_if(expr_if: &syn::ExprIf, fn_name: &str, skip: &[syn::Ident]) -> syn::ExprIf {
    let cond = &expr_if.cond;
    let cond_str = quote!(#cond).to_string();
    let cond_str = cond_str.split_whitespace().collect::<Vec<_>>().join(" ");

    // Wrap condition to log its result
    // We need to evaluate the condition, log it, then use the result
    let instrumented_cond: syn::Expr = syn::parse_quote! {
        {
            let __vtr_cond_result = #cond;
            tracing::trace!(
                target: "vtr::stroboscope",
                vtr_kind = "strobe_eval",
                function = #fn_name,
                expr = #cond_str,
                result = ?__vtr_cond_result,
                "  ⦿ EVAL {} = {:?}", #cond_str, __vtr_cond_result
            );
            __vtr_cond_result
        }
    };

    // Instrument then branch with "then" log
    let then_log: syn::Stmt = syn::parse_quote! {
        tracing::trace!(
            target: "vtr::stroboscope",
            vtr_kind = "strobe_branch",
            function = #fn_name,
            branch = "then",
            "  ⦿ BRANCH then"
        );
    };
    let mut then_stmts = vec![then_log];
    for stmt in &expr_if.then_branch.stmts {
        then_stmts.extend(strobe_stmt(stmt, fn_name, skip));
    }
    let instrumented_then = syn::Block {
        brace_token: expr_if.then_branch.brace_token,
        stmts: then_stmts,
    };

    // Instrument else branch if present
    let instrumented_else = expr_if.else_branch.as_ref().map(|(else_token, else_expr)| {
        let instrumented_else_expr: syn::Expr = match else_expr.as_ref() {
            syn::Expr::If(else_if) => {
                syn::Expr::If(strobe_if(else_if, fn_name, skip))
            }
            syn::Expr::Block(else_block) => {
                let else_log: syn::Stmt = syn::parse_quote! {
                    tracing::trace!(
                        target: "vtr::stroboscope",
                        vtr_kind = "strobe_branch",
                        function = #fn_name,
                        branch = "else",
                        "  ⦿ BRANCH else"
                    );
                };
                let mut else_stmts = vec![else_log];
                for stmt in &else_block.block.stmts {
                    else_stmts.extend(strobe_stmt(stmt, fn_name, skip));
                }
                syn::Expr::Block(syn::ExprBlock {
                    attrs: else_block.attrs.clone(),
                    label: else_block.label.clone(),
                    block: syn::Block {
                        brace_token: else_block.block.brace_token,
                        stmts: else_stmts,
                    },
                })
            }
            other => strobe_expr(other, fn_name, skip),
        };
        (*else_token, Box::new(instrumented_else_expr))
    });

    syn::ExprIf {
        attrs: expr_if.attrs.clone(),
        if_token: expr_if.if_token,
        cond: Box::new(instrumented_cond),
        then_branch: instrumented_then,
        else_branch: instrumented_else,
    }
}

/// Transform a match expression for stroboscope - log which arm matched
#[cfg(feature = "stroboscope")]
fn strobe_match(expr_match: &syn::ExprMatch, fn_name: &str, skip: &[syn::Ident]) -> syn::ExprMatch {
    let match_expr = &expr_match.expr;
    let match_expr_str = quote!(#match_expr).to_string();
    let match_expr_str = match_expr_str.split_whitespace().collect::<Vec<_>>().join(" ");

    // Instrument each arm
    let instrumented_arms: Vec<syn::Arm> = expr_match
        .arms
        .iter()
        .map(|arm| {
            let pat = &arm.pat;
            let pat_str = quote!(#pat).to_string();
            let pat_str = pat_str.split_whitespace().collect::<Vec<_>>().join(" ");

            let arm_log: syn::Stmt = syn::parse_quote! {
                tracing::trace!(
                    target: "vtr::stroboscope",
                    vtr_kind = "strobe_match",
                    function = #fn_name,
                    expr = #match_expr_str,
                    arm = #pat_str,
                    "  ⦿ MATCH {} → {}", #match_expr_str, #pat_str
                );
            };

            let instrumented_body = match &*arm.body {
                syn::Expr::Block(block) => {
                    let mut stmts = vec![arm_log];
                    for stmt in &block.block.stmts {
                        stmts.extend(strobe_stmt(stmt, fn_name, skip));
                    }
                    Box::new(syn::Expr::Block(syn::ExprBlock {
                        attrs: block.attrs.clone(),
                        label: block.label.clone(),
                        block: syn::Block {
                            brace_token: block.block.brace_token,
                            stmts,
                        },
                    }))
                }
                other => {
                    let instrumented = strobe_expr(other, fn_name, skip);
                    Box::new(syn::parse_quote!({
                        #arm_log
                        #instrumented
                    }))
                }
            };

            syn::Arm {
                attrs: arm.attrs.clone(),
                pat: arm.pat.clone(),
                guard: arm.guard.as_ref().map(|(if_token, guard_expr)| {
                    (*if_token, Box::new(strobe_expr(guard_expr, fn_name, skip)))
                }),
                fat_arrow_token: arm.fat_arrow_token,
                body: instrumented_body,
                comma: arm.comma,
            }
        })
        .collect();

    syn::ExprMatch {
        attrs: expr_match.attrs.clone(),
        match_token: expr_match.match_token,
        expr: Box::new(strobe_expr(&expr_match.expr, fn_name, skip)),
        brace_token: expr_match.brace_token,
        arms: instrumented_arms,
    }
}
