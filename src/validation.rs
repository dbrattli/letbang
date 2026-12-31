//! Validation that accumulates errors across independent `and!` bindings.

use std::marker::PhantomData;

use crate::builder::{Builder, DeferredComputation, MergeBuilder};
use crate::result::ResultBuilder;

/// A validated value, or every error found while validating it.
pub type Validation<T, E> = Result<T, Vec<E>>;

/// An error, or list of errors, that a validation collecting `E` can absorb.
///
/// This is what lets the steps of a `validation!` or `ValidationBuilder` block be
/// either a `Result<T, E>` or a `Validation<T, E>`.
#[diagnostic::on_unimplemented(
    message = "a validation collecting `{E}` errors cannot absorb `{Self}`",
    label = "expected an error of type `{E}` or `Vec<{E}>`",
    note = "convert the error first, for example with `map_err`"
)]
pub trait IntoErrors<E> {
    fn into_errors(self) -> Vec<E>;
}

impl<E> IntoErrors<E> for E {
    fn into_errors(self) -> Vec<E> {
        vec![self]
    }
}

impl<E> IntoErrors<E> for Vec<E> {
    fn into_errors(self) -> Vec<E> {
        self
    }
}

/// Converts a step's outcome, which may have a single error.
pub fn into_validation<T, X, E>(result: Result<T, X>) -> Validation<T, E>
where
    X: IntoErrors<E>,
{
    result.map_err(X::into_errors)
}

/// Combines two validations, with the errors of `left` first.
pub fn merge_validations<T, U, E>(
    left: Validation<T, E>,
    right: Validation<U, E>,
) -> Validation<(T, U), E> {
    match (left, right) {
        (Ok(left), Ok(right)) => Ok((left, right)),
        (Err(mut errors), Err(more)) => {
            errors.extend(more);
            Err(errors)
        }
        (Err(errors), Ok(_)) | (Ok(_), Err(errors)) => Err(errors),
    }
}

/// A builder for `Validation<T, E>` computations.
///
/// Bindings joined by `and!` are all checked and their errors are collected in
/// source order. A later `let!` may depend on earlier values, so it only runs
/// once everything before it has succeeded.
///
/// ```
/// use letbang::{builder, Validation, ValidationBuilder};
///
/// let sum: Validation<i32, &str> = builder! {
///     ValidationBuilder::new();
///     let! a = Err::<i32, _>("bad a");
///     and! b = Err::<i32, _>(vec!["bad b", "worse b"]);
///     return a + b;
/// };
///
/// assert_eq!(sum, Err(vec!["bad a", "bad b", "worse b"]));
/// ```
pub struct ValidationBuilder<E> {
    marker: PhantomData<fn() -> E>,
}

impl<E> ValidationBuilder<E> {
    pub fn new() -> Self {
        Self {
            marker: PhantomData,
        }
    }

    /// Like `Builder::bind`, but also accepts a `Result` with a single error.
    pub fn bind<T, U, X, F>(self, computation: Result<T, X>, f: F) -> Validation<U, E>
    where
        X: IntoErrors<E>,
        F: FnOnce(T) -> Validation<U, E>,
    {
        into_validation(computation).and_then(f)
    }

    /// Like `MergeBuilder::merge`, but either side may have a single error.
    pub fn merge<T, U, X, Y>(self, left: Result<T, X>, right: Result<U, Y>) -> Validation<(T, U), E>
    where
        X: IntoErrors<E>,
        Y: IntoErrors<E>,
    {
        merge_validations(into_validation(left), into_validation(right))
    }

    /// Everything except `merge` behaves like a `Result` with a `Vec` of errors.
    fn sequential(self) -> ResultBuilder<Vec<E>> {
        ResultBuilder::new()
    }
}

impl<E> Copy for ValidationBuilder<E> {}

impl<E> Clone for ValidationBuilder<E> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<E> Default for ValidationBuilder<E> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a, E: 'a> Builder<'a> for ValidationBuilder<E> {
    type Computation<T: 'a> = Validation<T, E>;
    type Deferred<T: 'a> = DeferredComputation<'a, Validation<T, E>>;
    type Error = Vec<E>;

    fn bind<T: 'a, U: 'a, F>(self, computation: Self::Computation<T>, f: F) -> Self::Computation<U>
    where
        F: FnOnce(T) -> Self::Computation<U> + 'a,
    {
        self.sequential().bind(computation, f)
    }

    fn return_<T>(self, value: T) -> Self::Computation<T>
    where
        T: 'a,
    {
        self.sequential().return_(value)
    }

    fn delay<T: 'a, F>(self, f: F) -> Self::Deferred<T>
    where
        F: FnOnce() -> Self::Computation<T> + 'a,
    {
        self.sequential().delay(f)
    }

    fn run<T: 'a>(self, deferred: Self::Deferred<T>) -> Self::Computation<T> {
        self.sequential().run(deferred)
    }

    fn try_with<T: 'a, F>(self, computation: Self::Computation<T>, f: F) -> Self::Computation<T>
    where
        F: FnOnce(Vec<E>) -> Self::Computation<T> + 'a,
    {
        self.sequential().try_with(computation, f)
    }

    fn for_<I, F>(self, iterable: I, f: F) -> Self::Computation<()>
    where
        I: IntoIterator + 'a,
        I::Item: 'a,
        F: FnMut(I::Item) -> Self::Computation<()> + 'a,
    {
        self.sequential().for_(iterable, f)
    }

    fn while_<C, F>(self, condition: C, f: F) -> Self::Computation<()>
    where
        C: FnMut() -> bool + 'a,
        F: FnMut() -> Self::Computation<()> + 'a,
    {
        self.sequential().while_(condition, f)
    }
}

impl<'a, E: 'a> MergeBuilder<'a> for ValidationBuilder<E> {
    fn merge<T: 'a, U: 'a>(
        self,
        left: Self::Computation<T>,
        right: Self::Computation<U>,
    ) -> Self::Computation<(T, U)> {
        ValidationBuilder::merge(self, left, right)
    }
}
