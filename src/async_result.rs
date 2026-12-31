//! Executor-agnostic asynchronous `Result` computations.

use std::future::Future;
use std::marker::PhantomData;
use std::pin::Pin;

use crate::builder::{Builder, DeferredComputation, MergeBuilder};

mod ops;
mod send;

pub use ops::merge;
pub use send::{SendAsyncResult, SendAsyncResultBuilder};

/// A boxed future producing a `Result<T, E>`.
///
/// The computation is lazy and does not require a particular async runtime.
pub type AsyncResult<'a, T, E> = Pin<Box<dyn Future<Output = Result<T, E>> + 'a>>;

/// A builder for asynchronous `Result` computations.
///
/// `let!` awaits one computation at a time. Computations joined by `and!` run
/// concurrently on the current task, and the first failure drops the others.
pub struct AsyncResultBuilder<'a, E> {
    marker: PhantomData<fn(&'a ()) -> E>,
}

impl<'a, E> AsyncResultBuilder<'a, E> {
    pub fn new() -> Self {
        Self {
            marker: PhantomData,
        }
    }
}

impl<'a, E> Copy for AsyncResultBuilder<'a, E> {}

impl<'a, E> Clone for AsyncResultBuilder<'a, E> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<'a, E> Default for AsyncResultBuilder<'a, E> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a, E: 'a> Builder<'a> for AsyncResultBuilder<'a, E> {
    type Computation<T: 'a> = AsyncResult<'a, T, E>;
    type Deferred<T: 'a> = DeferredComputation<'a, AsyncResult<'a, T, E>>;
    type Error = E;

    fn try_with<T: 'a, F>(self, computation: Self::Computation<T>, f: F) -> Self::Computation<T>
    where
        F: FnOnce(E) -> AsyncResult<'a, T, E> + 'a,
    {
        Box::pin(ops::try_with(computation, f))
    }

    fn bind<T: 'a, U: 'a, F>(self, computation: Self::Computation<T>, f: F) -> Self::Computation<U>
    where
        F: FnOnce(T) -> Self::Computation<U> + 'a,
    {
        Box::pin(ops::bind(computation, f))
    }

    fn return_<T>(self, value: T) -> Self::Computation<T>
    where
        T: 'a,
    {
        Box::pin(async move { Ok(value) })
    }

    fn delay<T: 'a, F>(self, f: F) -> Self::Deferred<T>
    where
        F: FnOnce() -> Self::Computation<T> + 'a,
    {
        Box::new(f)
    }

    fn run<T: 'a>(self, deferred: Self::Deferred<T>) -> Self::Computation<T> {
        deferred()
    }

    fn for_<I, F>(self, iterable: I, f: F) -> Self::Computation<()>
    where
        I: IntoIterator + 'a,
        I::Item: 'a,
        F: FnMut(I::Item) -> Self::Computation<()> + 'a,
    {
        Box::pin(ops::for_each(iterable, f))
    }

    fn while_<C, F>(self, condition: C, f: F) -> Self::Computation<()>
    where
        C: FnMut() -> bool + 'a,
        F: FnMut() -> Self::Computation<()> + 'a,
    {
        Box::pin(ops::while_loop(condition, f))
    }
}

impl<'a, E: 'a> MergeBuilder<'a> for AsyncResultBuilder<'a, E> {
    /// Runs both computations concurrently, stopping at the first failure.
    ///
    /// The left side is polled first, so its error wins if both are ready.
    fn merge<T: 'a, U: 'a>(
        self,
        left: Self::Computation<T>,
        right: Self::Computation<U>,
    ) -> Self::Computation<(T, U)> {
        Box::pin(ops::merge(left, right))
    }
}
