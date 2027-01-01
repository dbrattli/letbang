//! The join behind `and!` in `async_validation!`, which finishes every step.

use std::future::{Future, IntoFuture};
use std::pin::Pin;
use std::task::{Context, Poll};

use pin_project_lite::pin_project;

use super::side::{take_both, Side};

pin_project! {
    /// The future returned by `join`.
    pub struct Join<L, R>
    where
        L: Future,
        R: Future,
    {
        #[pin]
        left: Side<L, L::Output>,
        #[pin]
        right: Side<R, R::Output>,
    }
}

impl<L: Future, R: Future> Future for Join<L, R> {
    type Output = (L::Output, R::Output);

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        let join = self.project();
        let left = join.left.advance(context);
        let right = join.right.advance(context);
        take_both(left, right)
    }
}

/// Runs both computations concurrently until both are done, even if one fails.
pub fn join<L: IntoFuture, R: IntoFuture>(left: L, right: R) -> Join<L::IntoFuture, R::IntoFuture> {
    Join {
        left: Side::new(left.into_future()),
        right: Side::new(right.into_future()),
    }
}
