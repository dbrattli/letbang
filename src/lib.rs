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
pub use validation::{
    at, validate_all, validate_all_async, within, ErrorPath, IntoErrors, Located, PathSegment,
    Validation,
};

/// Functions that macro-generated code calls. Not part of the public API.
#[cfg(feature = "macros")]
#[doc(hidden)]
pub mod __private {
    pub use crate::concurrent::{convert_error, join as join_futures, merge as merge_futures};
    pub use crate::plain_statement::require_no_value;
    pub use crate::seq::sequence;
    pub use crate::unit_step::require_unit;
    pub use crate::validation::{collect_errors, into_validation};
}
