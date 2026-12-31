//! Validation that accumulates errors across independent `and!` bindings.

use std::marker::PhantomData;

use crate::builder::{Builder, DeferredComputation, MergeBuilder, ResultBuilder};

/// A validated value, or every error found while validating it.
pub type Validation<T, E> = Result<T, Vec<E>>;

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
///     let! a = Err::<i32, _>(vec!["bad a"]);
///     and! b = Err::<i32, _>(vec!["bad b"]);
///     return a + b;
/// };
///
/// assert_eq!(sum, Err(vec!["bad a", "bad b"]));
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
        match (left, right) {
            (Ok(left), Ok(right)) => Ok((left, right)),
            (Err(mut errors), Err(more)) => {
                errors.extend(more);
                Err(errors)
            }
            (Err(errors), Ok(_)) | (Ok(_), Err(errors)) => Err(errors),
        }
    }
}
