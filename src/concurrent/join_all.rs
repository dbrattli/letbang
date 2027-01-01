//! The join behind `validate_all_async`, which finishes every computation in a list.

use std::future::{poll_fn, Future};
use std::pin::Pin;
use std::task::Poll;

use super::side::Side;

/// Runs all computations concurrently until every one is done, keeping their order.
///
/// Each is boxed, so that it can be pinned while the list itself is not.
pub(crate) async fn join_all<F: Future>(
    computations: impl IntoIterator<Item = F>,
) -> Vec<F::Output> {
    let mut sides: Vec<Side<Pin<Box<F>>, F::Output>> = computations
        .into_iter()
        .map(|computation| Side::new(Box::pin(computation)))
        .collect();

    poll_fn(|context| {
        let mut unfinished = false;
        for side in &mut sides {
            unfinished |= Pin::new(side).advance(context).is_none();
        }
        if unfinished {
            Poll::Pending
        } else {
            Poll::Ready(())
        }
    })
    .await;

    sides.into_iter().filter_map(Side::into_output).collect()
}
