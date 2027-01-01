//! What the concurrent joins share.
//!
//! They use only standard future types, so they work with any executor.
//!
//! An `async fn` would reserve space for its arguments twice, which doubles with
//! every step of a group, since groups are nested. These futures store each step
//! once.

use std::future::Future;
use std::pin::Pin;
use std::task::{Context, Poll};

use pin_project_lite::pin_project;

pin_project! {
    /// One computation of a group, keeping its output until the others are ready.
    pub(crate) struct Side<C>
    where
        C: Future,
    {
        #[pin]
        computation: C,
        output: Option<C::Output>,
    }
}

impl<C: Future> Side<C> {
    pub(crate) fn new(computation: C) -> Self {
        Self {
            computation,
            output: None,
        }
    }

    /// Makes progress unless already finished, and returns where the output goes.
    pub(crate) fn advance(
        self: Pin<&mut Self>,
        context: &mut Context<'_>,
    ) -> &mut Option<C::Output> {
        let side = self.project();
        if side.output.is_none() {
            if let Poll::Ready(output) = side.computation.poll(context) {
                *side.output = Some(output);
            }
        }
        side.output
    }

    /// The output, if the computation has finished.
    pub(crate) fn into_output(self) -> Option<C::Output> {
        self.output
    }
}

/// Takes both outputs, once both are there.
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
