//! The concurrent join behind `and!` in `async_result!`.
//!
//! It uses only standard future types, so it works with any executor.

use std::future::{Future, IntoFuture};
use std::pin::Pin;
use std::task::{Context, Poll};

use pin_project_lite::pin_project;

pin_project! {
    /// One side of a merge, keeping its value until the other side is ready.
    struct MergeSide<C, T> {
        #[pin]
        computation: C,
        value: Option<T>,
    }
}

impl<C, T> MergeSide<C, T> {
    fn new(computation: C) -> Self {
        Self {
            computation,
            value: None,
        }
    }

    /// Makes progress unless already finished; fails if the computation did.
    fn advance<E>(self: Pin<&mut Self>, context: &mut Context<'_>) -> Result<(), E>
    where
        C: Future<Output = Result<T, E>>,
    {
        let side = self.project();
        if side.value.is_none() {
            if let Poll::Ready(result) = side.computation.poll(context) {
                *side.value = Some(result?);
            }
        }
        Ok(())
    }
}

pin_project! {
    /// The future returned by `merge`.
    ///
    /// An `async fn` would reserve space for its arguments twice, which doubles
    /// with every step of a group, since groups are nested merges.
    pub struct Merge<L, R, T, U> {
        #[pin]
        left: MergeSide<L, T>,
        #[pin]
        right: MergeSide<R, U>,
    }
}

impl<L, R, T, U, E> Future for Merge<L, R, T, U>
where
    L: Future<Output = Result<T, E>>,
    R: Future<Output = Result<U, E>>,
{
    type Output = Result<(T, U), E>;

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
        let mut merge = self.project();
        merge.left.as_mut().advance(context)?;
        merge.right.as_mut().advance(context)?;

        let (left, right) = (merge.left.project().value, merge.right.project().value);
        match (left.take(), right.take()) {
            (Some(left), Some(right)) => Poll::Ready(Ok((left, right))),
            (left_value, right_value) => {
                *left = left_value;
                *right = right_value;
                Poll::Pending
            }
        }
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
        left: MergeSide::new(left.into_future()),
        right: MergeSide::new(right.into_future()),
    }
}
