//! Blocks that start with their return type, and so convert the errors of steps.

use std::error::Error;
use std::future::{pending, ready, Future};
use std::num::{ParseFloatError, ParseIntError};

use futures::executor::block_on;
use letbang::{async_result, result};

#[derive(Debug, PartialEq)]
enum AppError {
    Int(ParseIntError),
    Float(ParseFloatError),
    Negative,
}

impl From<ParseIntError> for AppError {
    fn from(error: ParseIntError) -> Self {
        Self::Int(error)
    }
}

impl From<ParseFloatError> for AppError {
    fn from(error: ParseFloatError) -> Self {
        Self::Float(error)
    }
}

type AppResult<T> = Result<T, AppError>;

fn int(input: &str) -> Result<i32, ParseIntError> {
    input.parse()
}

fn float(input: &str) -> Result<f64, ParseFloatError> {
    input.parse()
}

fn not_negative(value: i32) -> AppResult<()> {
    if value < 0 {
        Err(AppError::Negative)
    } else {
        Ok(())
    }
}

fn int_error() -> AppError {
    AppError::Int(int("x").unwrap_err())
}

fn float_error() -> AppError {
    AppError::Float(float("x").unwrap_err())
}

#[test]
fn result_converts_the_errors_of_steps() {
    let sum = |a, b| {
        result! {
            -> Result<_, AppError>;
            let! a = int(a);
            do! not_negative(a);
            let! b = float(b);
            return f64::from(a) + b;
        }
    };

    assert_eq!(sum("1", "0.5"), Ok(1.5));
    assert_eq!(sum("x", "0.5"), Err(int_error()));
    assert_eq!(sum("-1", "0.5"), Err(AppError::Negative));
    assert_eq!(sum("1", "x"), Err(float_error()));
}

#[test]
fn result_converts_in_every_form() {
    let run = |items: &[&str], last: &str| {
        result! {
            -> AppResult<_>;
            for! item in items {
                let! _ = int(item);
            }
            match! int(last) {
                0 => { return 0.0; }
                _ => { return! float("x"); }
            }
        }
    };

    assert_eq!(run(&["1"], "0"), Ok(0.0));
    assert_eq!(run(&["1", "x"], "0"), Err(int_error()));
    assert_eq!(run(&["1"], "x"), Err(int_error()));
    assert_eq!(run(&["1"], "1"), Err(float_error()));
}

#[test]
fn a_try_handler_receives_the_converted_error() {
    let recover = |input| {
        result! {
            -> AppResult<_>;
            try! {
                let! value = int(input);
                do! not_negative(value);
                return value;
            } with error => {
                if error == AppError::Negative {
                    return 0;
                }
                return! Err(error);
            }
        }
    };

    assert_eq!(recover("2"), Ok(2));
    assert_eq!(recover("-2"), Ok(0));
    assert_eq!(recover("x"), Err(int_error()));
}

#[test]
fn errors_can_be_boxed() {
    let outcome = result! {
        -> Result<(), Box<dyn Error>>;
        let! _ = int("1");
        return! Err("plain text");
    };

    assert_eq!(outcome.unwrap_err().to_string(), "plain text");
}

#[test]
fn a_return_type_is_enough_to_infer_a_block_without_steps() {
    let sync = result! { -> AppResult<_>; return 1; };
    let asynchronous = async_result! { -> AppResult<_>; return 1; };

    assert_eq!(sync, Ok(1));
    assert_eq!(block_on(asynchronous), Ok(1));
}

#[test]
fn async_result_converts_the_errors_of_steps_and_groups() {
    let sum = |[a, b, c]: [&'static str; 3]| {
        block_on(async_result! {
            -> Result<_, AppError>;
            let! a = ready(int(a));
            let! b = ready(float(b));
            and! c: i32 = ready(int(c));
            and! () = ready(not_negative(a));
            return f64::from(a + c) + b;
        })
    };

    assert_eq!(sum(["1", "0.5", "2"]), Ok(3.5));
    assert_eq!(sum(["x", "0.5", "2"]), Err(int_error()));
    assert_eq!(sum(["1", "x", "y"]), Err(float_error()));
    assert_eq!(sum(["1", "0.5", "x"]), Err(int_error()));
    assert_eq!(sum(["-1", "0.5", "2"]), Err(AppError::Negative));
}

#[test]
fn a_converted_failure_stops_the_group() {
    let computation = async_result! {
        -> AppResult<_>;
        let! a = pending::<AppResult<i32>>();
        and! b = ready(int("x"));
        return a + b;
    };

    assert_eq!(block_on(computation), Err(int_error()));
}

#[test]
fn an_async_try_handler_receives_the_converted_error() {
    let recover = |input: &'static str| {
        block_on(async_result! {
            -> AppResult<_>;
            try! {
                let! value = ready(int(input));
                and! () = ready(not_negative(1));
                return value;
            } with error => {
                if error == int_error() {
                    return! ready(float("x").map(|_| 0));
                }
                return 1;
            }
        })
    };

    assert_eq!(recover("2"), Ok(2));
    assert_eq!(recover("x"), Err(float_error()));
}

#[test]
fn a_converting_future_is_send_and_can_borrow_earlier_values() {
    fn require_send<F: Future + Send>(future: F) -> F {
        future
    }
    async fn parse(input: &str) -> Result<i32, ParseIntError> {
        int(input)
    }
    async fn parse_float(input: &str) -> Result<f64, ParseFloatError> {
        float(input)
    }
    let computation = require_send(async_result! {
        -> AppResult<_>;
        let input = "2".to_owned();
        let! a = parse(&input);
        and! b = parse_float(&input);
        return f64::from(a) + b;
    });

    assert_eq!(block_on(computation), Ok(4.0));
}

#[test]
fn a_group_is_send_even_if_the_converted_error_is_not() {
    fn require_send<F: Future + Send>(future: F) -> F {
        future
    }
    let computation = require_send(async_result! {
        -> Result<_, Box<dyn Error>>;
        let! a = ready(int("1"));
        and! b = ready(float("0.5"));
        and! c = ready(int("2"));
        let! () = ready(not_negative(a).map_err(|_| "negative"));
        return f64::from(a + c) + b;
    });

    assert_eq!(block_on(computation).unwrap(), 3.5);
}
