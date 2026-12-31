use std::cell::Cell;

use letbang::{builder, option, result, OptionBuilder, ResultBuilder};

fn half(x: i32) -> Result<i32, &'static str> {
    if x % 2 == 0 {
        Ok(x / 2)
    } else {
        Err("odd number")
    }
}

fn half_option(x: i32) -> Option<i32> {
    if x % 2 == 0 {
        Some(x / 2)
    } else {
        None
    }
}

#[test]
fn result_try_with_recovers_an_error() {
    let demo = result! {
        try! {
            let! value = half(3);
            return value;
        } with error => {
            return if error == "odd number" { 7 } else { 8 };
        }
    };

    assert_eq!(demo, Ok(7));
}

#[test]
fn result_try_with_skips_the_handler_on_success() {
    let handled = Cell::new(false);
    let handled_ref = &handled;
    let demo = result! {
        try! {
            let! value = half(8);
            return value;
        } with _error => {
            do! {
                handled_ref.set(true);
                Ok::<(), &str>(())
            };
            return 0;
        }
    };

    assert_eq!(demo, Ok(4));
    assert!(!handled.get());
}

#[test]
fn result_try_with_supports_return_bang() {
    let demo = result! {
        try! {
            return! half(3);
        } with _error => {
            return 5;
        }
    };

    assert_eq!(demo, Ok(5));
}

#[test]
fn builder_result_try_with_recovers_an_error() {
    let demo = builder! {
        ResultBuilder::<&str>::new();
        try! {
            let! value = half(3);
            return value;
        } with error => {
            return if error == "odd number" { 7 } else { 8 };
        }
    };

    assert_eq!(demo, Ok(7));
}

#[test]
fn builder_option_try_with_recovers_none() {
    let demo = builder! {
        OptionBuilder::new();
        try! {
            let! value = half_option(3);
            return value;
        } with _ => {
            return 99;
        }
    };

    assert_eq!(demo, Some(99));
}

#[test]
fn option_try_with_recovers_none() {
    let demo = option! {
        try! {
            let! value = half_option(3);
            return value;
        } with _ => {
            return 99;
        }
    };

    assert_eq!(demo, Some(99));
}
