//! The joins behind `and!` in `async_result!` and `async_validation!`, and behind
//! `validate_all_async`.

#[cfg(feature = "macros")]
mod convert_error;
#[cfg(feature = "macros")]
mod join;
mod join_all;
#[cfg(feature = "macros")]
mod merge;
mod side;

#[cfg(feature = "macros")]
pub use convert_error::convert_error;
#[cfg(feature = "macros")]
pub use join::join;
pub(crate) use join_all::join_all;
#[cfg(feature = "macros")]
pub use merge::merge;
