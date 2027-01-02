#![doc = include_str!("../README.md")]
#![warn(missing_docs)]

mod builder;
mod concurrent;
mod option;
#[cfg(feature = "macros")]
mod plain_statement;
mod result;
#[cfg(feature = "macros")]
mod seq;
#[cfg(feature = "macros")]
mod unit_step;
mod validation;

pub use builder::{Builder, DeferredComputation, MergeBuilder};
#[cfg(feature = "macros")]
pub use letbang_macros::{
    async_result, async_validation, builder, option, result, seq, validation,
};
pub use option::OptionBuilder;
pub use result::ResultBuilder;
pub use validation::located::{at, within, ErrorPath, Located, PathSegment};
pub use validation::{into_validation, validate_all, validate_all_async, IntoErrors, Validation};

#[cfg(feature = "macros")]
#[doc(hidden)]
pub mod __private;
