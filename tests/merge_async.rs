use std::cell::Cell;
use std::future::pending;

use futures::channel::oneshot;
use futures::executor::block_on;
use futures::FutureExt;
use letbang::{builder, AsyncResult, AsyncResultBuilder};

fn ready<'a>(value: i32) -> AsyncResult<'a, i32, &'static str> {
    Box::pin(async move { Ok(value) })
}

fn fail<'a>(error: &'static str) -> AsyncResult<'a, i32, &'static str> {
    Box::pin(async move { Err(error) })
}

struct SetOnDrop<'a>(&'a Cell<bool>);

impl Drop for SetOnDrop<'_> {
    fn drop(&mut self) {
        self.0.set(true);
    }
}

/// Never completes, and records when it is cancelled.
fn hang(cancelled: &Cell<bool>) -> AsyncResult<'_, i32, &'static str> {
    Box::pin(async move {
        let _guard = SetOnDrop(cancelled);
        pending().await
    })
}

#[test]
fn and_binds_every_value() {
    let computation = builder! {
        AsyncResultBuilder::<&str>::new();
        let! a = ready(1);
        and! b = ready(2);
        and! c = ready(3);
        return (a, b, c);
    };

    assert_eq!(block_on(computation), Ok((1, 2, 3)));
}

#[test]
fn and_runs_steps_concurrently() {
    let (sender, receiver) = oneshot::channel();
    let receive: AsyncResult<i32, &str> =
        Box::pin(async move { receiver.await.map_err(|_| "sender dropped") });
    let send: AsyncResult<i32, &str> = Box::pin(async move {
        sender.send(1).map_err(|_| "receiver dropped")?;
        Ok(2)
    });

    let mut computation = builder! {
        AsyncResultBuilder::<&str>::new();
        let! received = receive;
        and! sent = send;
        return (received, sent);
    };

    // The first step can only finish because the second runs alongside it.
    assert_eq!((&mut computation).now_or_never(), None);
    assert_eq!((&mut computation).now_or_never(), Some(Ok((1, 2))));
}

#[test]
fn and_stops_at_the_first_failure_and_cancels_the_rest() {
    let first_cancelled = Cell::new(false);
    let last_cancelled = Cell::new(false);
    let (first, last) = (&first_cancelled, &last_cancelled);
    let slow_failure: AsyncResult<i32, &str> = Box::pin(async {
        futures::pending!();
        Err("stop")
    });

    let mut computation = builder! {
        AsyncResultBuilder::<&str>::new();
        let! a = hang(first);
        and! b = slow_failure;
        and! c = hang(last);
        return a + b + c;
    };

    assert_eq!((&mut computation).now_or_never(), None);
    assert!(!first_cancelled.get() && !last_cancelled.get());

    assert_eq!((&mut computation).now_or_never(), Some(Err("stop")));
    assert!(first_cancelled.get() && last_cancelled.get());
}

#[test]
fn and_reports_the_first_error_in_source_order_when_both_are_ready() {
    let computation = builder! {
        AsyncResultBuilder::<&str>::new();
        let! a = fail("left");
        and! b = fail("right");
        return a + b;
    };

    assert_eq!(block_on(computation), Err("left"));
}

#[test]
fn and_cancels_unfinished_steps_before_a_try_handler_runs() {
    let cancelled = Cell::new(false);
    let cancelled = &cancelled;

    let computation = builder! {
        AsyncResultBuilder::<&str>::new();
        try! {
            let! a = hang(cancelled);
            and! b = fail("stop");
            return (a + b, false);
        } with _error => {
            return (0, cancelled.get());
        }
    };

    assert_eq!(computation.now_or_never(), Some(Ok((0, true))));
}
