//! The join behind `and!` in `async_result!`, which stops at the first failure.

use std::future::{Future, IntoFuture};
use std::pin::Pin;
use std::task::{Context, Poll};

use pin_project_lite::pin_project;

use super::side::{take_both, Side};

pin_project! {
    /// The future returned by `merge`.
    ///
    /// It keeps only the values of finished sides, since an error ends it at once. It
    /// can therefore be `Send` even if the error type is not.
    pub struct Merge<L, R, T, U> {
        #[pin]
        left: Side<L, T>,
        #[pin]
        right: Side<R, U>,
    }
}

impl<L, R, T, U, E> Future for Merge<L, R, T, U>
where
    L: Future<Output = Result<T, E>>,
    R: Future<Output = Result<U, E>>,
{
    type Output = Result<(T, U), E>;

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        let merge = self.project();
        let left = merge.left.try_advance(context, |outcome| outcome)?;
        let right = merge.right.try_advance(context, |outcome| outcome)?;
        take_both(left, right).map(Ok)
    }
}

/// Runs both computations concurrently, stopping at the first failure.
///
/// The left side is polled first, so its error wins if both are ready. Dropping
/// the future, as awaiting it does after a failure, drops an unfinished side.
pub fn merge<T, U, E, L, R>(left: L, right: R) -> Merge<L::IntoFuture, R::IntoFuture, T, U>
where
    L: IntoFuture<Output = Result<T, E>>,
    R: IntoFuture<Output = Result<U, E>>,
{
    Merge {
        left: Side::new(left.into_future()),
        right: Side::new(right.into_future()),
    }
}
