#![doc = include_str!("../README.md")]

mod builder;
mod merge;
mod option;
mod plain_statement;
mod result;
mod unit_step;
mod validation;

pub use builder::{Builder, DeferredComputation, MergeBuilder};
pub use letbang_macros::{async_result, builder, option, result, validation};
pub use option::OptionBuilder;
pub use result::ResultBuilder;
pub use validation::{IntoErrors, Validation};

/// Functions that macro-generated code calls. Not part of the public API.
#[doc(hidden)]
pub mod __private {
    pub use crate::merge::merge as merge_futures;
    pub use crate::plain_statement::require_no_value;
    pub use crate::unit_step::require_unit;
    pub use crate::validation::{collect_errors, into_validation};
}
