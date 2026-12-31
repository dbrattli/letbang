#![doc = include_str!("../README.md")]

mod builder;
mod merge;
mod option;
mod parser;
mod result;
mod state;
mod validation;

pub use builder::{Builder, DeferredComputation, MergeBuilder};
pub use letbang_macros::{async_result, builder, option, result, validation};
pub use option::OptionBuilder;
pub use parser::{ParseError, ParseResult, Parser, ParserBuilder};
pub use result::ResultBuilder;
pub use state::{State, StateBuilder};
pub use validation::{IntoErrors, Validation, ValidationBuilder};

/// Functions that macro-generated code calls. Not part of the public API.
#[doc(hidden)]
pub mod __private {
    pub use crate::merge::merge as merge_futures;
    pub use crate::validation::{into_validation, merge_validations};
}
