//! The iterator behind `seq!`.
//!
//! An `async` block is the only stable way to write code that pauses and resumes. A
//! `seq!` block is one that pauses at each `yield`, after leaving the item in a slot
//! that the iterator reads. No executor is involved.

use std::future::{poll_fn, Future};
use std::iter::FusedIterator;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, Waker};

/// Where a block leaves an item for the iterator.
///
/// It is shared and locked so that a sequence can be `Send`. The two sides take
/// turns, so the lock is always free.
pub struct Slot<T>(Arc<Mutex<Option<T>>>);

impl<T> Slot<T> {
    fn lock(&self) -> MutexGuard<'_, Option<T>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Leaves `item` in the slot, and pauses the block until the next one is wanted.
    pub async fn put(&self, item: T) {
        *self.lock() = Some(item);
        let mut paused = false;
        poll_fn(|_| {
            if paused {
                return Poll::Ready(());
            }
            paused = true;
            Poll::Pending
        })
        .await;
    }
}

/// The iterator that a `seq!` block produces.
#[must_use = "a `seq!` block does nothing until its items are requested"]
pub struct Seq<T, F> {
    slot: Slot<T>,
    /// The rest of the block, until it ends.
    block: Option<Pin<Box<F>>>,
}

/// Creates the sequence of the items that `block` puts in the slot.
pub fn sequence<T, F>(block: impl FnOnce(Slot<T>) -> F) -> Seq<T, F>
where
    F: Future<Output = ()>,
{
    let slot = Slot(Arc::new(Mutex::new(None)));
    let block = block(Slot(Arc::clone(&slot.0)));
    Seq {
        slot,
        block: Some(Box::pin(block)),
    }
}

impl<T, F: Future<Output = ()>> Iterator for Seq<T, F> {
    type Item = T;

    fn next(&mut self) -> Option<T> {
        let block = self.block.as_mut()?;
        let mut context = Context::from_waker(Waker::noop());
        if block.as_mut().poll(&mut context).is_ready() {
            // Also drops what the block still holds.
            self.block = None;
        }
        self.slot.lock().take()
    }
}

impl<T, F: Future<Output = ()>> FusedIterator for Seq<T, F> {}
