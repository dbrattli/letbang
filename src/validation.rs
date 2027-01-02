//! Validation that accumulates errors across independent `and!` bindings.

pub mod located;

use std::future::IntoFuture;

use crate::concurrent::join_all;

/// A validated value, or every error found while validating it.
pub type Validation<T, E> = Result<T, Vec<E>>;

/// An error, or list of errors, that a validation collecting `E` can absorb.
///
/// This is what lets the steps of a `validation!` block be either a
/// `Result<T, E>` or a `Validation<T, E>`.
#[diagnostic::on_unimplemented(
    message = "a validation collecting `{E}` errors cannot absorb `{Self}`",
    label = "expected an error of type `{E}` or `Vec<{E}>`",
    note = "convert the error first, for example with `map_err`"
)]
pub trait IntoErrors<E> {
    /// The errors as a list, which has one item for a single error.
    fn into_errors(self) -> Vec<E>;

    /// Adds the errors to those already collected.
    fn append_to(self, errors: &mut Vec<E>)
    where
        Self: Sized,
    {
        errors.extend(self.into_errors());
    }
}

impl<E> IntoErrors<E> for E {
    fn into_errors(self) -> Vec<E> {
        vec![self]
    }

    fn append_to(self, errors: &mut Vec<E>) {
        errors.push(self);
    }
}

impl<E> IntoErrors<E> for Vec<E> {
    fn into_errors(self) -> Vec<E> {
        self
    }
}

/// Turns a result with a single error into a [`Validation`].
///
/// The steps of a `validation!` block do not need this, and neither does `return!`.
/// It is for an ordinary function that returns a `Validation`, where one check gives
/// a single error. A result that is already a `Validation` is returned unchanged.
///
/// The error keeps its type, and `?` does not convert the errors inside a list. If the
/// function collects another type of error, convert it first with `map_err`.
///
/// ```
/// use letbang::{into_validation, validate_all, Validation};
///
/// fn list(input: Option<&str>) -> Result<&str, String> {
///     input.ok_or_else(|| "no ports given".to_owned())
/// }
///
/// fn port(input: &str) -> Result<u16, String> {
///     input.parse().map_err(|_| format!("bad port: {input}"))
/// }
///
/// fn ports(input: Option<&str>) -> Validation<Vec<u16>, String> {
///     let list = into_validation(list(input))?;
///     validate_all(list.split(','), port)
/// }
///
/// assert_eq!(ports(None), Err(vec!["no ports given".to_owned()]));
/// assert_eq!(
///     ports(Some("80,x,y")),
///     Err(vec!["bad port: x".to_owned(), "bad port: y".to_owned()])
/// );
/// ```
pub fn into_validation<T, X, E>(result: Result<T, X>) -> Validation<T, E>
where
    X: IntoErrors<E>,
{
    result.map_err(X::into_errors)
}

/// The value of a step, or `None` after adding its errors to `errors`.
///
/// `errors` comes first so that the compiler knows its type before it checks the
/// step, and then reports a wrong error type at the step.
pub fn collect_errors<T, X, E>(errors: &mut Vec<E>, result: Result<T, X>) -> Option<T>
where
    X: IntoErrors<E>,
{
    match result {
        Ok(value) => Some(value),
        Err(error) => {
            error.append_to(errors);
            None
        }
    }
}

/// Checks every item, collecting the values, or the errors of all that fail.
///
/// `check` can return a `Result<T, E>` or a `Validation<T, E>`. To stop at the
/// first error instead, collect an iterator into a `Result<Vec<T>, E>`. For an
/// asynchronous `check`, use [`validate_all_async`].
///
/// ```
/// use letbang::validate_all;
///
/// let parse = |input: &str| input.parse::<u8>().map_err(|_| format!("bad: {input}"));
///
/// assert_eq!(validate_all(["1", "2"], parse), Ok(vec![1, 2]));
/// assert_eq!(
///     validate_all(["1", "x", "y"], parse),
///     Err(vec!["bad: x".to_owned(), "bad: y".to_owned()])
/// );
/// ```
pub fn validate_all<I, T, X, E>(
    items: I,
    mut check: impl FnMut(I::Item) -> Result<T, X>,
) -> Validation<Vec<T>, E>
where
    I: IntoIterator,
    X: IntoErrors<E>,
{
    let mut errors = Vec::new();
    let mut values = Vec::new();
    for item in items {
        values.extend(collect_errors(&mut errors, check(item)));
    }
    if errors.is_empty() {
        Ok(values)
    } else {
        Err(errors)
    }
}

/// Checks every item concurrently, collecting the values, or the errors of all that fail.
///
/// This is [`validate_all`] for an asynchronous `check`. All checks finish, also
/// after a failure, and the values or errors are in the order of the items.
///
/// Nothing runs until the future is awaited. Then every check starts at once, so
/// split a long list into parts if they use a limited resource, such as connections.
/// All checks share one task, and each is polled whenever any of them wakes it.
///
/// ```
/// use futures::executor::block_on;
/// use letbang::validate_all_async;
///
/// async fn free_email(email: &str) -> Result<&str, String> {
///     if email.starts_with("ada@") {
///         Err(format!("{email} is in use"))
///     } else {
///         Ok(email)
///     }
/// }
///
/// let check = |emails| block_on(validate_all_async(emails, free_email));
///
/// assert_eq!(check(["bob@a.com", "eve@a.com"]), Ok(vec!["bob@a.com", "eve@a.com"]));
/// assert_eq!(
///     check(["ada@a.com", "ada@b.com"]),
///     Err(vec!["ada@a.com is in use".to_owned(), "ada@b.com is in use".to_owned()])
/// );
/// ```
pub async fn validate_all_async<I, F, T, X, E>(
    items: I,
    mut check: impl FnMut(I::Item) -> F,
) -> Validation<Vec<T>, E>
where
    I: IntoIterator,
    F: IntoFuture<Output = Result<T, X>>,
    X: IntoErrors<E>,
{
    let checks = items.into_iter().map(|item| check(item).into_future());
    let outcomes = join_all(checks).await;
    validate_all(outcomes, |outcome| outcome)
}
