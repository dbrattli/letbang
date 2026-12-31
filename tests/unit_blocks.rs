//! Blocks without a value, and ordinary statements between the steps.

use std::cell::RefCell;
use std::future::ready;

use futures::executor::block_on;
use letbang::{async_result, builder, option, result, validation, ResultBuilder, Validation};

type Log = RefCell<Vec<i32>>;

fn record(log: &Log, value: i32) -> Result<(), String> {
    if value < 0 {
        return Err(format!("{value} is negative"));
    }
    log.borrow_mut().push(value);
    Ok(())
}

#[test]
fn blocks_can_end_in_a_step_or_a_condition() {
    let log = &Log::default();
    let direct = |value: i32| {
        result! {
            do! record(log, value);
            if value > 1 {
                do! record(log, value - 10);
            }
        }
    };
    let built = |value: i32| {
        builder! {
            ResultBuilder::<String>::new();
            do! record(log, value);
            if value > 1 {
                do! record(log, value - 10);
            }
        }
    };

    for (value, expected) in [
        (1, Ok(())),
        (2, Err("-8 is negative".to_owned())),
        (20, Ok(())),
        (-1, Err("-1 is negative".to_owned())),
    ] {
        assert_eq!(direct(value), expected);
        assert_eq!(built(value), expected);
    }
    assert_eq!(*log.borrow(), [1, 1, 2, 2, 20, 10, 20, 10]);
}

#[test]
fn the_other_blocks_can_end_without_a_return() {
    let log = &Log::default();
    let looped = option! {
        for! value in [1, 2] {
            do! record(log, value).ok();
        }
    };
    assert_eq!(looped, Some(()));

    let awaited = async_result! { do! ready(record(log, -3)); };
    assert_eq!(block_on(awaited), Err("-3 is negative".to_owned()));

    let validated: Validation<(), String> = validation! {
        let! _a = record(log, -4);
        and! _b = record(log, -5);
        do! record(log, 6);
    };
    assert_eq!(validated.unwrap_err().len(), 2);

    let recovered = result! {
        try! {
            do! record(log, -7);
        } with error => {
            do! record(log, error.len() as i32);
        }
    };
    assert_eq!(recovered, Ok::<_, String>(()));
    assert_eq!(*log.borrow(), [1, 2, 14]);
}

#[test]
fn plain_statements_run_in_order_with_the_steps() {
    let log = &Log::default();
    let direct = result! {
        let mut total = 0;
        for! value in [1, 2] {
            total += value;
            do! record(log, total);
        }
        log.borrow_mut().push(100);
        assert_eq!(total, 3);
        do! record(log, -1);
        log.borrow_mut().push(101);
        return total;
    };
    let built = builder! {
        ResultBuilder::<String>::new();
        log.borrow_mut().push(200);
        do! record(log, 1);
        assert!(log.borrow().len() > 1);
        do! record(log, -1);
        log.borrow_mut().push(201);
    };

    assert_eq!(direct, Err("-1 is negative".to_owned()));
    assert_eq!(built, Err("-1 is negative".to_owned()));
    assert_eq!(*log.borrow(), [1, 3, 100, 200, 1]);
}
