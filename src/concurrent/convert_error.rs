//! Converts the error of a step joined by `and!` in an `async_result!` block.

use std::future::{Future, IntoFuture};
use std::marker::PhantomData;
use std::pin::Pin;
use std::task::{Context, Poll};

use pin_project_lite::pin_project;

pin_project! {
    /// The future returned by `convert_error`.
    pub struct ConvertError<C, E> {
        #[pin]
        computation: C,
        error: PhantomData<fn() -> E>,
    }
}

impl<C, T, X, E> Future for ConvertError<C, E>
where
    C: Future<Output = Result<T, X>>,
    E: From<X>,
{
    type Output = Result<T, E>;

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        let outcome = self.project().computation.poll(context);
        outcome.map(|outcome| outcome.map_err(E::from))
    }
}

/// Converts the error of a computation, so that a group has one error type.
pub fn convert_error<T, X, E, C>(computation: C) -> ConvertError<C::IntoFuture, E>
where
    C: IntoFuture<Output = Result<T, X>>,
    E: From<X>,
{
    ConvertError {
        computation: computation.into_future(),
        error: PhantomData,
    }
}
