//! The check behind `do!`, which has nowhere to put a value.

/// The value of a step that is run only for its effect. Only `()` implements it.
#[diagnostic::on_unimplemented(
    message = "`do!` would discard a value of type `{Self}`",
    label = "this step produces a value",
    note = "use `let! _ = ...;` to ignore the value"
)]
pub trait UnitValue {}

impl UnitValue for () {}

/// Accepts the value of a `do!` step.
///
/// ```
/// let done = letbang::option! { do! Some(()); let! _ = Some(1); return 2; };
/// assert_eq!(done, Some(2));
/// ```
///
/// ```compile_fail
/// let done = letbang::option! { do! Some(1); return 2; };
/// ```
///
/// ```compile_fail
/// let done = letbang::builder! { letbang::OptionBuilder; do! Some(1); return 2; };
/// ```
pub fn require_unit<T: UnitValue>(_value: T) {}
