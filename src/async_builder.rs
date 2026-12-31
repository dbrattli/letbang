//! Executor-agnostic asynchronous `Result` computations.

use std::future::Future;
use std::marker::PhantomData;
use std::pin::Pin;

use crate::builder::DeferredComputation;
use crate::Builder;

/// A boxed future producing a `Result<T, E>`.
///
/// The computation is lazy and does not require a particular async runtime.
pub type AsyncResult<'a, T, E> = Pin<Box<dyn Future<Output = Result<T, E>> + 'a>>;

/// A builder for asynchronous `Result` computations.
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
        Box::pin(async move {
            match computation.await {
                Ok(value) => Ok(value),
                Err(error) => f(error).await,
            }
        })
    }

    fn bind<T: 'a, U: 'a, F>(self, computation: Self::Computation<T>, f: F) -> Self::Computation<U>
    where
        F: FnOnce(T) -> Self::Computation<U> + 'a,
    {
        Box::pin(async move {
            let value = computation.await?;
            f(value).await
        })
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
        Box::pin(async move {
            let mut f = f;
            for item in iterable {
                f(item).await?;
            }
            Ok(())
        })
    }

    fn while_<C, F>(self, condition: C, f: F) -> Self::Computation<()>
    where
        C: FnMut() -> bool + 'a,
        F: FnMut() -> Self::Computation<()> + 'a,
    {
        Box::pin(async move {
            let mut condition = condition;
            let mut f = f;
            while condition() {
                f().await?;
            }
            Ok(())
        })
    }
}
