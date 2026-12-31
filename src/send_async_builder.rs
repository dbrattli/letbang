//! Asynchronous `Result` computations that can move between threads.
//!
//! `Builder` cannot require `Send` of the closures passed to it, so this
//! builder provides the same operations as inherent methods instead.

use std::future::Future;
use std::marker::PhantomData;
use std::pin::Pin;

use crate::async_ops;
use crate::builder::DeferredComputation;

/// Like `AsyncResult`, but `Send`, as multi-threaded executors require.
pub type SendAsyncResult<'a, T, E> = Pin<Box<dyn Future<Output = Result<T, E>> + Send + 'a>>;

/// A builder for `SendAsyncResult` computations.
///
/// It behaves like `AsyncResultBuilder`, but everything the block captures or
/// holds between steps must be `Send`.
pub struct SendAsyncResultBuilder<'a, E> {
    marker: PhantomData<fn(&'a ()) -> E>,
}

impl<'a, E> Copy for SendAsyncResultBuilder<'a, E> {}

impl<'a, E> Clone for SendAsyncResultBuilder<'a, E> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<'a, E> Default for SendAsyncResultBuilder<'a, E> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a, E> SendAsyncResultBuilder<'a, E> {
    pub fn new() -> Self {
        Self {
            marker: PhantomData,
        }
    }
}

impl<'a, E: 'a> SendAsyncResultBuilder<'a, E> {
    pub fn bind<T: 'a, U: 'a, F>(
        self,
        computation: SendAsyncResult<'a, T, E>,
        f: F,
    ) -> SendAsyncResult<'a, U, E>
    where
        F: FnOnce(T) -> SendAsyncResult<'a, U, E> + Send + 'a,
    {
        Box::pin(async_ops::bind(computation, f))
    }

    pub fn return_<T: Send + 'a>(self, value: T) -> SendAsyncResult<'a, T, E> {
        Box::pin(async move { Ok(value) })
    }

    pub fn delay<T: 'a, F>(self, f: F) -> DeferredComputation<'a, SendAsyncResult<'a, T, E>>
    where
        F: FnOnce() -> SendAsyncResult<'a, T, E> + 'a,
    {
        Box::new(f)
    }

    pub fn run<T: 'a>(
        self,
        deferred: DeferredComputation<'a, SendAsyncResult<'a, T, E>>,
    ) -> SendAsyncResult<'a, T, E> {
        deferred()
    }

    pub fn try_with<T: 'a, F>(
        self,
        computation: SendAsyncResult<'a, T, E>,
        f: F,
    ) -> SendAsyncResult<'a, T, E>
    where
        F: FnOnce(E) -> SendAsyncResult<'a, T, E> + Send + 'a,
    {
        Box::pin(async_ops::try_with(computation, f))
    }

    pub fn for_<I, F>(self, iterable: I, f: F) -> SendAsyncResult<'a, (), E>
    where
        I: IntoIterator + Send + 'a,
        I::IntoIter: Send,
        I::Item: Send,
        F: FnMut(I::Item) -> SendAsyncResult<'a, (), E> + Send + 'a,
    {
        Box::pin(async_ops::for_each(iterable, f))
    }

    pub fn while_<C, F>(self, condition: C, f: F) -> SendAsyncResult<'a, (), E>
    where
        C: FnMut() -> bool + Send + 'a,
        F: FnMut() -> SendAsyncResult<'a, (), E> + Send + 'a,
    {
        Box::pin(async_ops::while_loop(condition, f))
    }

    pub fn merge<T: Send + 'a, U: Send + 'a>(
        self,
        left: SendAsyncResult<'a, T, E>,
        right: SendAsyncResult<'a, U, E>,
    ) -> SendAsyncResult<'a, (T, U), E> {
        Box::pin(async_ops::merge(left, right))
    }
}
