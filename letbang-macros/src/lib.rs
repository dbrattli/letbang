//! The macros of [`letbang`](https://docs.rs/letbang), which exports them.
//!
//! Use that crate instead of this one: the generated code calls functions in it.

#![warn(missing_docs)]

use proc_macro::TokenStream;
use syn::parse_macro_input;

mod binding_group;
mod builder_lowering;
mod choice;
mod control_flow;
mod crate_path;
mod direct_lowering;
mod flow;
mod sequence_lowering;
mod syntax;
mod unit_step;
mod validation_group;

/// Runs steps in order, stopping at the first `Err`.
///
/// Steps are a `Result<T, E>`, and so is the block. All steps have the same error
/// type, unless the block starts with its return type.
///
/// ```
/// use letbang::result;
///
/// fn half(x: i32) -> Result<i32, String> {
///     if x % 2 == 0 { Ok(x / 2) } else { Err(format!("{x} is odd")) }
/// }
///
/// let quarter = |x| result! {
///     let! y = half(x);
///     let! z = half(y);
///     return z;
/// };
///
/// assert_eq!(quarter(8), Ok(2));
/// assert_eq!(quarter(6), Err("3 is odd".to_owned()));
/// ```
///
/// With a return type, which can be any alias of `Result`, the error of each step is
/// converted with `From`, as `?` does:
///
/// ```
/// use std::error::Error;
/// use letbang::result;
///
/// let sum = |a: &str, b: &str| result! {
///     -> Result<_, Box<dyn Error>>;
///     let! a = a.parse::<i32>();
///     let! b = b.parse::<f64>();
///     return f64::from(a) + b;
/// };
///
/// assert_eq!(sum("1", "0.5").unwrap(), 1.5);
/// assert_eq!(sum("1", "x").unwrap_err().to_string(), "invalid float literal");
/// ```
#[proc_macro]
pub fn result(input: TokenStream) -> TokenStream {
    let syntax::TypedBody { returns, body } = parse_macro_input!(input as syntax::TypedBody);
    let kind = direct_lowering::DirectKind::Result(returns.as_ref());
    direct_lowering::expand_direct(body, kind).into()
}

/// Runs steps in order, stopping at the first `None`.
///
/// Steps are an `Option<T>`, and so is the block.
///
/// ```
/// use letbang::option;
///
/// let initials = |first: &str, last: &str| option! {
///     let! first = first.chars().next();
///     let! last = last.chars().next();
///     return format!("{first}{last}");
/// };
///
/// assert_eq!(initials("Ada", "Lovelace"), Some("AL".to_owned()));
/// assert_eq!(initials("Ada", ""), None);
/// ```
#[proc_macro]
pub fn option(input: TokenStream) -> TokenStream {
    let body = parse_macro_input!(input as syntax::CeBody);
    direct_lowering::expand_direct(body, direct_lowering::DirectKind::Option).into()
}

/// Validates in steps, collecting every error of those joined by `and!`.
///
/// Steps can be a `Result<T, E>` or a `Validation<T, E>`, and the block is a
/// `Validation<T, E>`. A failure stops the block once its group is done.
///
/// ```
/// use letbang::validation;
///
/// fn positive(x: i32) -> Result<i32, String> {
///     if x > 0 { Ok(x) } else { Err(format!("{x} is not positive")) }
/// }
///
/// let sum = validation! {
///     let! a = positive(-1);
///     and! b = positive(0);
///     return a + b;
/// };
///
/// assert_eq!(sum, Err(vec!["-1 is not positive".to_owned(), "0 is not positive".to_owned()]));
/// ```
#[proc_macro]
pub fn validation(input: TokenStream) -> TokenStream {
    let body = parse_macro_input!(input as syntax::CeBody);
    direct_lowering::expand_direct(body, direct_lowering::DirectKind::Validation).into()
}

/// Runs asynchronous steps in order, as a future of a `Result`.
///
/// Steps can be any futures of a `Result`. Those joined by `and!` run
/// concurrently, and the first failure drops the unfinished ones. The block
/// takes ownership of the variables it uses, like `async move`, and its future
/// is `Send` when everything it holds is.
///
/// The block can start with its return type, such as `-> Result<_, Error>;`, to
/// convert the errors of its steps, as in `result!`.
///
/// ```
/// use letbang::async_result;
///
/// async fn double(x: i32) -> Result<i32, String> {
///     Ok(x * 2)
/// }
///
/// let sum = async_result! {
///     let! a = double(1);
///     and! b = double(2);
///     return a + b;
/// };
///
/// assert_eq!(futures::executor::block_on(sum), Ok(6));
/// ```
#[proc_macro]
pub fn async_result(input: TokenStream) -> TokenStream {
    let syntax::TypedBody { returns, body } = parse_macro_input!(input as syntax::TypedBody);
    let kind = direct_lowering::DirectKind::AsyncResult(returns.as_ref());
    direct_lowering::expand_direct(body, kind).into()
}

/// Validates in asynchronous steps, as a future of a `Validation`.
///
/// Steps can be any futures of a `Result<T, E>` or a `Validation<T, E>`. Those joined
/// by `and!` run concurrently, and all of them finish, so that every error is
/// collected. A failure stops the block once its group is done. The block takes
/// ownership of the variables it uses, like `async_result!`.
///
/// ```
/// use letbang::async_validation;
///
/// async fn free(name: &str) -> Result<&str, String> {
///     if name == "ada" { Err(format!("{name} is taken")) } else { Ok(name) }
/// }
///
/// let names = async_validation! {
///     let! first = free("ada");
///     and! second = free("alan");
///     return (first, second);
/// };
///
/// assert_eq!(futures::executor::block_on(names), Err(vec!["ada is taken".to_owned()]));
/// ```
#[proc_macro]
pub fn async_validation(input: TokenStream) -> TokenStream {
    let body = parse_macro_input!(input as syntax::CeBody);
    direct_lowering::expand_direct(body, direct_lowering::DirectKind::AsyncValidation).into()
}

/// Produces a lazy sequence of the items that the block yields.
///
/// The block is an iterator, and runs only as far as its items are requested. It
/// supports `yield`, `yield!`, `for!`, `while!`, `if`, `match`, `let`, and ordinary
/// statements, but no steps. It takes ownership of the variables it uses, like a
/// `move` closure, and is `Send` when everything it holds is.
///
/// ```
/// use letbang::seq;
///
/// let countdown = seq! {
///     for! n in (1..=3).rev() {
///         yield n.to_string();
///     }
///     yield "go!".to_owned();
/// };
///
/// assert_eq!(countdown.collect::<Vec<_>>(), ["3", "2", "1", "go!"]);
/// ```
///
/// A function that calls itself with `yield!` must return a
/// `Box<dyn Iterator<Item = T>>`, since the type would otherwise contain itself.
#[proc_macro]
pub fn seq(input: TokenStream) -> TokenStream {
    let body = parse_macro_input!(input with syntax::parse_sequence);
    sequence_lowering::expand_sequence(&body).into()
}

/// Runs steps with a builder, which decides what happens between them.
///
/// The block starts with the builder, which must be `Copy`. Each form then calls one
/// of its methods, such as `bind` for `let!`. They can come from the `Builder` trait
/// or be inherent methods. The block takes ownership of the variables it uses.
///
/// ```
/// use letbang::{builder, OptionBuilder};
///
/// let sum = builder! {
///     OptionBuilder::new();
///     let! a = Some(1);
///     let! b = Some(2);
///     return a + b;
/// };
///
/// assert_eq!(sum, Some(3));
/// ```
#[proc_macro]
pub fn builder(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as syntax::BuilderInput);
    builder_lowering::expand_builder(input).into()
}
