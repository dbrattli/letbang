//! Computation-expression macros for Rust.
//!
//! This crate is a spike, not a complete implementation of F#-style
//! computation expressions. See the crate README for the supported grammar
//! and the intentionally different lowering strategies.

mod async_result;
mod builder;
mod option;
mod parser;
mod result;
mod state;
mod validation;

pub use async_result::{AsyncResult, AsyncResultBuilder, SendAsyncResult, SendAsyncResultBuilder};
pub use builder::{Builder, DeferredComputation, MergeBuilder};
pub use letbang_macros::{builder, option, result};
pub use option::OptionBuilder;
pub use parser::{ParseError, ParseResult, Parser, ParserBuilder};
pub use result::ResultBuilder;
pub use state::{State, StateBuilder};
pub use validation::{IntoErrors, Validation, ValidationBuilder};
