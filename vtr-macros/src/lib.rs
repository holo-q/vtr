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

    let entry_log = if all_fields.is_empty() {
        quote! {
            tracing::info!(
                target: "vtr::instrument",
                vtr_kind = "scope_enter",
                "→ {}", #fn_name_str
            );
        }
    } else {
        quote! {
            tracing::info!(
                target: "vtr::instrument",
                vtr_kind = "scope_enter",
                #(#all_fields,)*
                "→ {}", #fn_name_str
            );
        }
    };

    let exit_log = quote! {
        tracing::info!(
            target: "vtr::instrument",
            vtr_kind = "scope_exit",
            duration_ms = __vtr_elapsed.as_millis() as u64,
            "← {} ({:?})", #fn_name_str, __vtr_elapsed
        );
    };

    let expanded = if is_async {
        quote! {
            #(#attrs)*
            #vis #sig {
                #entry_log
                let __vtr_start = std::time::Instant::now();
                let __vtr_result = async move #block.await;
                let __vtr_elapsed = __vtr_start.elapsed();
                #exit_log
                __vtr_result
            }
        }
    } else {
        quote! {
            #(#attrs)*
            #vis #sig {
                #entry_log
                let __vtr_start = std::time::Instant::now();
                let __vtr_result = (|| #block)();
                let __vtr_elapsed = __vtr_start.elapsed();
                #exit_log
                __vtr_result
            }
        }
    };

    Ok(expanded)
}

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// TIER 2: STRUCTURAL INSTRUMENTATION (TODO)
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

// #[vtr::branches] - log control flow decisions
// #[vtr::state_machine("name", observe = "field")] - detect state transitions
// #[vtr::async_lifecycle] - track future spawning/polling/completion
// #[vtr::resource("name")] with #[acquire]/#[release]

// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━
// TIER 3: STROBOSCOPE (TODO)
// ━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━

// #[vtr::stroboscope] - total execution capture
// See docs/stroboscope_vision.md for the full design
