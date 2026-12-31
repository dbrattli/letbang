//! The check behind plain statements, which have nowhere to put a value.

/// The value of a plain statement. Only `()` implements it.
///
/// Anything else may be a step that was meant to run with `let!` or `do!`.
#[diagnostic::on_unimplemented(
    message = "this statement would discard a value of type `{Self}`",
    label = "this produces a value",
    note = "use `let!` or `do!` to run a step, or `let _ = ...;` to ignore the value"
)]
pub trait NoValue {}

impl NoValue for () {}

/// Accepts the value of a plain statement.
///
/// ```
/// let mut items = Vec::new();
/// let done = letbang::option! { items.push(1); let _ = items.pop(); return 2; };
/// assert_eq!(done, Some(2));
/// ```
///
/// ```compile_fail
/// let done = letbang::option! { Some(1); return 2; };
/// ```
///
/// ```compile_fail
/// let done = letbang::builder! { letbang::OptionBuilder; Some(1); return 2; };
/// ```
pub fn require_no_value<T: NoValue>(_value: T) {}
