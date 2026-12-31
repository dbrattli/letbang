use std::cell::Cell;
use std::future::{pending, ready, Future};
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Mutex;
use std::thread;

use futures::channel::oneshot;
use futures::executor::block_on;
use futures::FutureExt;
use letbang::async_result;

struct Connection {
    name: String,
}

async fn connect(name: &str) -> Result<Connection, String> {
    if name.is_empty() {
        Err("no name".to_owned())
    } else {
        Ok(Connection {
            name: name.to_owned(),
        })
    }
}

async fn query(connection: &Connection, value: usize) -> Result<usize, String> {
    if value < 10 {
        Ok(connection.name.len() + value)
    } else {
        Err(format!("{value} is too large"))
    }
}

struct SetOnDrop<'a>(&'a Cell<bool>);

impl Drop for SetOnDrop<'_> {
    fn drop(&mut self) {
        self.0.set(true);
    }
}

/// Never completes, and records when it is cancelled.
async fn hang(cancelled: &Cell<bool>) -> Result<i32, &'static str> {
    let _guard = SetOnDrop(cancelled);
    pending().await
}

#[test]
fn steps_can_borrow_earlier_values() {
    let computation = async_result! {
        let! connection = connect("db");
        let! a = query(&connection, 1);
        let! b: usize = query(&connection, a);
        and! c = query(&connection, 3);
        return (connection.name, b, c);
    };

    assert_eq!(block_on(computation), Ok(("db".to_owned(), 5, 5)));
}

#[test]
fn the_first_failure_skips_later_steps() {
    async fn should_not_run(_: Connection) -> Result<(), String> {
        panic!("a step ran after a failure")
    }

    let computation = async_result! {
        let! connection = connect("");
        do! should_not_run(connection);
        return 1;
    };

    assert_eq!(block_on(computation), Err("no name".to_owned()));
}

#[test]
fn loops_can_share_values_with_the_rest_of_the_block() {
    let computation = async_result! {
        let! connection = connect("db");
        let mut total = 0;
        for! value in 1..=2 {
            let! first = query(&connection, value);
            let! second = query(&connection, first);
            let _ = { total += second; };
        }
        while! total < 20 {
            let _ = { total += 1; };
            let! _ = query(&connection, 1);
        }
        return! query(&connection, total - 15);
    };

    assert_eq!(block_on(computation), Ok(7));
}

#[test]
fn the_block_is_lazy_and_accepts_boxed_futures() {
    let calls = Cell::new(0);
    let calls = &calls;
    let step = move || -> Pin<Box<dyn Future<Output = Result<i32, String>>>> {
        calls.set(calls.get() + 1);
        Box::pin(ready(Ok(1)))
    };

    let computation = async_result! {
        let! a = step();
        and! b = step();
        return a + b;
    };

    assert_eq!(calls.get(), 0);
    assert_eq!(block_on(computation), Ok(2));
    assert_eq!(calls.get(), 2);
}

#[test]
fn and_runs_steps_concurrently() {
    let (sender, receiver) = oneshot::channel();
    let receive = async move { receiver.await.map_err(|_| "sender dropped") };
    let send = async move { sender.send(1).map_err(|_| "receiver dropped") };

    let computation = async_result! {
        let! received = receive;
        and! _sent = send;
        and! last = ready(Ok(3));
        return (received, last);
    };
    let mut computation = Box::pin(computation);

    // The first step can only finish because the second runs alongside it.
    assert_eq!((&mut computation).now_or_never(), None);
    assert_eq!((&mut computation).now_or_never(), Some(Ok((1, 3))));
}

#[test]
fn and_cancels_unfinished_steps_before_a_try_handler_runs() {
    let cancelled = Cell::new(false);
    let cancelled = &cancelled;

    let computation = async_result! {
        try! {
            let! a = hang(cancelled);
            and! b: i32 = ready(Err("stop"));
            return (a + b, "");
        } with error => {
            let was_cancelled = cancelled.get();
            let! code = ready(if was_cancelled { Ok(1) } else { Err("still running") });
            return (code, error);
        }
    };

    assert_eq!(computation.now_or_never(), Some(Ok((1, "stop"))));
}

#[test]
fn the_future_is_send_when_its_contents_are() {
    let total = Mutex::new(1);
    let computation = async_result! {
        let! connection = connect("db");
        let current = *total.lock().unwrap();
        // The guard is not `Send`, but is dropped before the next step.
        let! a = query(&connection, current);
        and! b = query(&connection, current);
        try! {
            let! c = query(&connection, 10);
            return a + b + c;
        } with _error => {
            return a + b;
        }
    };

    let value = thread::spawn(move || block_on(computation)).join().unwrap();
    assert_eq!(value, Ok(6));
}

#[test]
fn the_block_can_hold_values_that_are_not_send() {
    let base = Rc::new(1);
    let computation = async_result! {
        let! a = ready(Ok::<_, String>(2));
        return a + *base;
    };

    assert_eq!(block_on(computation), Ok(3));
}

#[test]
fn a_late_failure_cancels_the_whole_group() {
    let first_cancelled = Cell::new(false);
    let last_cancelled = Cell::new(false);
    let (first, last) = (&first_cancelled, &last_cancelled);
    let slow_failure = async {
        futures::pending!();
        Err::<i32, _>("stop")
    };

    let computation = async_result! {
        let! a = hang(first);
        and! b = slow_failure;
        and! c = hang(last);
        return a + b + c;
    };
    let mut computation = Box::pin(computation);

    assert_eq!((&mut computation).now_or_never(), None);
    assert!(!first_cancelled.get() && !last_cancelled.get());

    assert_eq!((&mut computation).now_or_never(), Some(Err("stop")));
    assert!(first_cancelled.get() && last_cancelled.get());
}

#[test]
fn the_first_error_in_source_order_wins_when_both_are_ready() {
    let computation = async_result! {
        let! a: i32 = ready(Err("left"));
        and! b: i32 = ready(Err("right"));
        return a + b;
    };

    assert_eq!(block_on(computation), Err("left"));
}

#[test]
fn a_failure_stops_the_loop() {
    let visited = Cell::new(0);
    let visited = &visited;
    let visit = move |value| async move {
        visited.set(value);
        if value == 2 {
            Err("stop")
        } else {
            Ok(())
        }
    };

    let computation = async_result! {
        for! value in 1..=3 {
            do! visit(value);
        }
        return ();
    };

    assert_eq!(block_on(computation), Err("stop"));
    assert_eq!(visited.get(), 2);
}

#[test]
fn a_group_is_not_much_larger_than_its_steps() {
    async fn step(value: u8) -> Result<u8, String> {
        let buffer = [value; 256];
        ready(()).await;
        Ok(buffer[0])
    }

    let steps = size_of_val(&step(0)) * 8;
    let group = async_result! {
        let! a = step(1);
        and! b = step(1);
        and! c = step(1);
        and! d = step(1);
        and! e = step(1);
        and! f = step(1);
        and! g = step(1);
        and! h = step(1);
        return a + b + c + d + e + f + g + h;
    };

    assert!(size_of_val(&group) < steps * 2);
    assert_eq!(block_on(group), Ok(8));
}
