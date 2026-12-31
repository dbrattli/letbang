//! The behavior shared by the asynchronous `Result` builders.
//!
//! These functions name no `Send` bound. Each returned future is `Send` exactly
//! when its inputs are, so a builder chooses by the bounds it declares.

use std::future::{poll_fn, Future};
use std::pin::Pin;
use std::task::{Context, Poll};

pub(super) async fn bind<T, U, E, C, F, R>(computation: C, f: F) -> Result<U, E>
where
    C: Future<Output = Result<T, E>>,
    F: FnOnce(T) -> R,
    R: Future<Output = Result<U, E>>,
{
    let next = f(computation.await?);
    next.await
}

pub(super) async fn try_with<T, E, C, F, R>(computation: C, f: F) -> Result<T, E>
where
    C: Future<Output = Result<T, E>>,
    F: FnOnce(E) -> R,
    R: Future<Output = Result<T, E>>,
{
    let handler = match computation.await {
        Ok(value) => return Ok(value),
        Err(error) => f(error),
    };
    handler.await
}

pub(super) async fn for_each<I, E, F, R>(iterable: I, mut f: F) -> Result<(), E>
where
    I: IntoIterator,
    F: FnMut(I::Item) -> R,
    R: Future<Output = Result<(), E>>,
{
    for item in iterable {
        f(item).await?;
    }
    Ok(())
}

pub(super) async fn while_loop<E, C, F, R>(mut condition: C, mut f: F) -> Result<(), E>
where
    C: FnMut() -> bool,
    F: FnMut() -> R,
    R: Future<Output = Result<(), E>>,
{
    while condition() {
        f().await?;
    }
    Ok(())
}

/// One side of a merge, keeping its value until the other side is ready.
struct MergeSide<C, T> {
    computation: C,
    value: Option<T>,
}

impl<C, T> MergeSide<C, T> {
    fn new(computation: C) -> Self {
        Self {
            computation,
            value: None,
        }
    }

    /// Makes progress unless already finished; fails if the computation did.
    fn advance<E>(&mut self, context: &mut Context<'_>) -> Result<(), E>
    where
        C: Future<Output = Result<T, E>> + Unpin,
    {
        if self.value.is_none() {
            if let Poll::Ready(result) = Pin::new(&mut self.computation).poll(context) {
                self.value = Some(result?);
            }
        }
        Ok(())
    }
}

/// Runs both computations concurrently, stopping at the first failure.
///
/// The left side is polled first, so its error wins if both are ready.
pub(super) async fn merge<T, U, E, L, R>(left: L, right: R) -> Result<(T, U), E>
where
    L: Future<Output = Result<T, E>> + Unpin,
    R: Future<Output = Result<U, E>> + Unpin,
{
    // Owned by this future, so an unfinished side is dropped on failure.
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
