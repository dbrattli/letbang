use std::cell::Cell;
use std::future::{ready, Future};
use std::sync::Mutex;

use futures::channel::oneshot;
use futures::executor::block_on;
use futures::FutureExt;
use letbang::{async_validation, validate_all, validate_all_async, validation, Validation};

async fn positive(value: i32) -> Result<i32, String> {
    if value > 0 {
        Ok(value)
    } else {
        Err(format!("{value} is not positive"))
    }
}

async fn both_positive([a, b]: [i32; 2]) -> Validation<i32, String> {
    async_validation! {
        let! a = positive(a);
        and! b = positive(b);
        return a + b;
    }
    .await
}

#[test]
fn and_collects_single_and_multiple_errors_in_source_order() {
    let check = |a, b, c, d| {
        block_on(async_validation! {
            let! a = positive(a);
            and! rest: i32 = both_positive([b, c]);
            and! d = positive(d);
            return a + rest + d;
        })
    };

    assert_eq!(check(1, 2, 3, 4), Ok(10));
    assert_eq!(
        check(-1, -2, -3, 4),
        Err(vec![
            "-1 is not positive".to_owned(),
            "-2 is not positive".to_owned(),
            "-3 is not positive".to_owned(),
        ])
    );
}

#[test]
fn and_runs_steps_concurrently_and_finishes_them_after_a_failure() {
    let (sender, receiver) = oneshot::channel::<i32>();
    let finished = Cell::new(false);
    let finished = &finished;
    let slow = async move {
        let value = receiver.await.map_err(|_| "sender dropped")?;
        finished.set(true);
        Err::<i32, _>(if value == 1 { "late" } else { "wrong value" })
    };
    let mut computation = Box::pin(async_validation! {
        let! a = slow;
        and! b = ready(Err::<i32, _>("early"));
        and! _sent = async move { sender.send(1).map_err(|_| "receiver dropped") };
        return a + b;
    });

    assert_eq!((&mut computation).now_or_never(), None);
    assert!(!finished.get());
    assert_eq!(
        (&mut computation).now_or_never(),
        Some(Err(vec!["late", "early"]))
    );
}

#[test]
fn a_failed_group_skips_later_steps() {
    async fn should_not_run(_: i32) -> Result<(), String> {
        panic!("a step after a failed group ran")
    }

    let computation = async_validation! {
        let! a = positive(0);
        and! b = positive(1);
        do! should_not_run(a + b);
        return a;
    };

    assert_eq!(
        block_on(computation),
        Err(vec!["0 is not positive".to_owned()])
    );
}

#[test]
fn later_steps_can_borrow_earlier_values() {
    async fn length(name: &str) -> Result<usize, String> {
        Ok(name.len())
    }

    let computation = async_validation! {
        let! name = ready(Ok::<_, String>("letbang".to_owned()));
        for! limit in [1, 2] {
            let! _ = positive(limit);
        }
        let! a = length(&name);
        and! b = length(&name);
        return a + b;
    };

    assert_eq!(block_on(computation), Ok(14));
}

#[test]
fn a_try_handler_receives_every_error() {
    let computation = async_validation! {
        try! {
            let! a = positive(-1);
            and! b = positive(-2);
            return a + b;
        } with errors => {
            return! positive(errors.len() as i32);
        }
    };

    assert_eq!(block_on(computation), Ok(2));
}

#[test]
fn the_future_is_send_when_its_contents_are() {
    fn require_send<F: Future + Send>(future: F) -> F {
        future
    }
    let total = Mutex::new(1);
    let computation = require_send(async_validation! {
        let! a = positive(1);
        and! b = positive(2);
        let sum = { *total.lock().unwrap() += a + b; };
        let () = sum;
        return total.into_inner().unwrap();
    });

    assert_eq!(block_on(computation), Ok(4));
}

#[test]
fn a_group_is_not_much_larger_than_its_steps() {
    async fn step(value: u8) -> Result<u8, String> {
        let buffer = [value; 256];
        ready(()).await;
        Ok(buffer[0])
    }

    let steps = size_of_val(&step(0)) * 6;
    let group = async_validation! {
        let! a = step(1);
        and! b = step(1);
        and! c = step(1);
        and! d = step(1);
        and! e = step(1);
        and! f = step(1);
        return a + b + c + d + e + f;
    };

    assert!(size_of_val(&group) < steps * 2);
    assert_eq!(block_on(group), Ok(6));
}

#[test]
fn validate_all_checks_every_item_and_accepts_validations() {
    let pair = |(a, b): (&str, &str)| -> Validation<(u8, u8), String> {
        let parse = |input: &str| input.parse::<u8>().map_err(|_| format!("bad: {input}"));
        validation! {
            let! a = parse(a);
            and! b = parse(b);
            return (a, b);
        }
    };
    let check = |items: [(&'static str, &'static str); 2]| -> Validation<_, String> {
        validate_all(items, pair)
    };

    assert_eq!(check([("1", "2"), ("3", "4")]), Ok(vec![(1, 2), (3, 4)]));
    assert_eq!(
        check([("a", "2"), ("b", "c")]),
        Err(vec![
            "bad: a".to_owned(),
            "bad: b".to_owned(),
            "bad: c".to_owned(),
        ])
    );
}

#[test]
fn validate_all_async_collects_values_or_errors_in_item_order() {
    let check = |pairs: [[i32; 2]; 2]| {
        block_on(async_validation! {
            let! first = positive(pairs[0][0]);
            and! sums = validate_all_async(pairs, both_positive);
            return (first, sums);
        })
    };

    assert_eq!(check([[1, 2], [3, 4]]), Ok((1, vec![3, 7])));
    assert_eq!(
        check([[-1, 2], [-3, -4]]),
        Err(vec![
            "-1 is not positive".to_owned(),
            "-1 is not positive".to_owned(),
            "-3 is not positive".to_owned(),
            "-4 is not positive".to_owned(),
        ])
    );
}

#[test]
fn validate_all_async_accepts_an_empty_list() {
    let values = block_on(validate_all_async([], positive));

    assert_eq!(values, Ok::<_, Vec<String>>(vec![]));
}

#[test]
fn validate_all_async_runs_checks_concurrently_and_finishes_them_after_a_failure() {
    let (first_sender, first) = oneshot::channel::<&str>();
    let (second_sender, second) = oneshot::channel::<&str>();
    let started = Cell::new(0);
    let mut computation = Box::pin(validate_all_async([first, second], |receiver| {
        started.set(started.get() + 1);
        async move { Err::<(), _>(receiver.await.unwrap_or("sender dropped")) }
    }));

    assert_eq!(started.get(), 0);
    assert_eq!((&mut computation).now_or_never(), None);
    assert_eq!(started.get(), 2);

    second_sender.send("second").unwrap();
    assert_eq!((&mut computation).now_or_never(), None);

    first_sender.send("first").unwrap();
    let outcome: Option<Validation<Vec<()>, &str>> = (&mut computation).now_or_never();
    assert_eq!(outcome, Some(Err(vec!["first", "second"])));
}

#[test]
fn validate_all_async_is_send_when_its_contents_are() {
    fn require_send<F: Future + Send>(future: F) -> F {
        future
    }
    let computation = require_send(async_validation! {
        let! values = validate_all_async(vec![1, 2], positive);
        return values;
    });

    let values: Validation<_, String> = block_on(computation);
    assert_eq!(values, Ok(vec![1, 2]));
}
