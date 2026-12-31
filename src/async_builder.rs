//! Executor-agnostic asynchronous `Result` computations.

use std::future::{poll_fn, Future};
use std::marker::PhantomData;
use std::pin::Pin;
use std::task::{Context, Poll};

use crate::builder::DeferredComputation;
use crate::{Builder, MergeBuilder};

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

/// One side of a merge, keeping its value until the other side is ready.
struct MergeSide<'a, T, E> {
    computation: AsyncResult<'a, T, E>,
    value: Option<T>,
}

impl<'a, T, E> MergeSide<'a, T, E> {
    fn new(computation: AsyncResult<'a, T, E>) -> Self {
        Self {
            computation,
            value: None,
        }
    }

    /// Makes progress unless already finished; fails if the computation did.
    fn advance(&mut self, context: &mut Context<'_>) -> Result<(), E> {
        if self.value.is_none() {
            if let Poll::Ready(result) = self.computation.as_mut().poll(context) {
                self.value = Some(result?);
            }
        }
        Ok(())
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
        Box::pin(async move {
            // Owned by this block, so an unfinished side is dropped on failure.
            let mut left = MergeSide::new(left);
            let mut right = MergeSide::new(right);

            poll_fn(|context| {
                left.advance(context)?;
                right.advance(context)?;

                match (left.value.take(), right.value.take()) {
                    (Some(left), Some(right)) => Poll::Ready(Ok((left, right))),
                    (left_value, right_value) => {
                        left.value = left_value;
                        right.value = right_value;
                        Poll::Pending
                    }
                }
            })
            .await
        })
    }
}
