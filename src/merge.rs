//! The join behind `and!` in `async_result!`, which stops at the first failure.

use std::future::{Future, IntoFuture};
use std::pin::Pin;
use std::task::{Context, Poll};

use pin_project_lite::pin_project;

use crate::side::{take_both, Side};

/// Takes the error of a side that has failed.
fn take_error<T, E>(output: &mut Option<Result<T, E>>) -> Option<E> {
    output.take_if(|output| output.is_err())?.err()
}

pin_project! {
    /// The future returned by `merge`.
    pub struct Merge<L, R>
    where
        L: Future,
        R: Future,
    {
        #[pin]
        left: Side<L>,
        #[pin]
        right: Side<R>,
    }
}

impl<L, R, T, U, E> Future for Merge<L, R>
where
    L: Future<Output = Result<T, E>>,
    R: Future<Output = Result<U, E>>,
{
    type Output = Result<(T, U), E>;

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        let merge = self.project();
        let left = merge.left.advance(context);
        if let Some(error) = take_error(left) {
            return Poll::Ready(Err(error));
        }
        let right = merge.right.advance(context);
        if let Some(error) = take_error(right) {
            return Poll::Ready(Err(error));
        }
        take_both(left, right).map(|(left, right)| Ok((left?, right?)))
    }
}

/// Runs both computations concurrently, stopping at the first failure.
///
/// The left side is polled first, so its error wins if both are ready. Dropping
/// the future, as awaiting it does after a failure, drops an unfinished side.
pub fn merge<T, U, E, L, R>(left: L, right: R) -> Merge<L::IntoFuture, R::IntoFuture>
where
    L: IntoFuture<Output = Result<T, E>>,
    R: IntoFuture<Output = Result<U, E>>,
{
    Merge {
        left: Side::new(left.into_future()),
        right: Side::new(right.into_future()),
    }
}
