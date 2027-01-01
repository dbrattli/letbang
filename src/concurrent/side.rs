//! What the concurrent joins share.
//!
//! They use only standard future types, so they work with any executor.
//!
//! An `async fn` would reserve space for its arguments twice, which doubles with
//! every step of a group, since groups are nested. These futures store each step
//! once.

use std::convert::Infallible;
use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use pin_project_lite::pin_project;

pin_project! {
    /// One computation of a group, keeping its output until the others are ready.
    ///
    /// What it keeps, `T`, is the whole output or only the part worth keeping.
    pub(crate) struct Side<C, T> {
        #[pin]
        computation: C,
        output: Option<T>,
    }
}

impl<C: Future, T> Side<C, T> {
    pub(crate) fn new(computation: C) -> Self {
        Self {
            computation,
            output: None,
        }
    }

    /// Makes progress unless already finished, and returns where the output goes.
    ///
    /// `accept` decides what to keep of the output, or fails without keeping anything.
    pub(crate) fn try_advance<E>(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
        accept: impl FnOnce(C::Output) -> Result<T, E>,
    ) -> Result<&mut Option<T>, E> {
        let side = self.project();
        if side.output.is_none() {
            if let Poll::Ready(output) = side.computation.poll(context) {
                *side.output = Some(accept(output)?);
            }
        }
        Ok(side.output)
    }

    /// The output, if the computation has finished.
    pub(crate) fn into_output(self) -> Option<T> {
        self.output
    }
}

impl<C: Future> Side<C, C::Output> {
    /// Like `try_advance`, keeping the whole output.
    pub(crate) fn advance(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
    ) -> &mut Option<C::Output> {
        match self.try_advance(context, Ok::<_, Infallible>) {
            Ok(output) => output,
            Err(never) => match never {},
        }
    }
}

/// Takes both outputs, once both are there.
#[cfg(feature = "macros")]
pub(crate) fn take_both<A, B>(left: &mut Option<A>, right: &mut Option<B>) -> Poll<(A, B)> {
    match (left.take(), right.take()) {
        (Some(left), Some(right)) => Poll::Ready((left, right)),
        (left_output, right_output) => {
            *left = left_output;
            *right = right_output;
            Poll::Pending
        }
    }
}
