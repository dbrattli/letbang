//! The concurrent join behind `and!` in `async_result!`.
//!
//! It uses only `std`, so it works with any executor.

use std::future::{poll_fn, Future, IntoFuture};
use std::pin::{pin, Pin};
use std::task::{Context, Poll};

/// One side of a merge, keeping its value until the other side is ready.
struct MergeSide<'a, C, T> {
    computation: Pin<&'a mut C>,
    value: Option<T>,
}

impl<'a, C, T> MergeSide<'a, C, T> {
    fn new(computation: Pin<&'a mut C>) -> Self {
        Self {
            computation,
            value: None,
        }
    }

    /// Makes progress unless already finished; fails if the computation did.
    fn advance<E>(&mut self, context: &mut Context<'_>) -> Result<(), E>
    where
        C: Future<Output = Result<T, E>>,
    {
        if self.value.is_none() {
            if let Poll::Ready(result) = self.computation.as_mut().poll(context) {
                self.value = Some(result?);
            }
        }
        Ok(())
    }
}

/// Runs both computations concurrently, stopping at the first failure.
///
/// The left side is polled first, so its error wins if both are ready.
pub async fn merge<T, U, E, L, R>(left: L, right: R) -> Result<(T, U), E>
where
    L: IntoFuture<Output = Result<T, E>>,
    R: IntoFuture<Output = Result<U, E>>,
{
    // Owned by this future, so an unfinished side is dropped on failure.
    let left = pin!(left.into_future());
    let right = pin!(right.into_future());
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
}
