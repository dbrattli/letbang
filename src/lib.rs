//! Computational-expression macros for Rust.
//!
//! This crate is a spike, not a complete implementation of F#-style
//! computational expressions. See the crate README for the supported grammar
//! and the intentionally different lowering strategies.

pub mod async_builder;
mod async_ops;
pub mod builder;
pub mod send_async_builder;
pub mod validation;

pub use async_builder::{AsyncResult, AsyncResultBuilder};
pub use builder::{
    Builder, DeferredComputation, MergeBuilder, OptionBuilder, ParseError, ParseResult, Parser,
    ParserBuilder, ResultBuilder, State, StateBuilder,
};
pub use letbang_macros::{builder, option, result};
pub use send_async_builder::{SendAsyncResult, SendAsyncResultBuilder};
pub use validation::{IntoErrors, Validation, ValidationBuilder};
