use futures::executor::block_on;
use letbang::{builder, AsyncResult, AsyncResultBuilder};

fn async_half(x: i32) -> AsyncResult<'static, i32, &'static str> {
    Box::pin(async move {
        if x % 2 == 0 {
            Ok(x / 2)
        } else {
            Err("odd number")
        }
    })
}

#[test]
fn async_result_builder_try_with_awaits_handler() {
    let computation = builder! {
        AsyncResultBuilder::<&str>::new();
        try! {
            let! value = async_half(3);
            return value;
        } with _error => {
            return! async_half(8);
        }
    };

    assert_eq!(block_on(computation), Ok(4));
}

#[test]
fn async_result_builder_try_with_recovers_error_value() {
    let computation = builder! {
        AsyncResultBuilder::<&str>::new();
        try! {
            return! async_half(3);
        } with error => {
            return if error == "odd number" { 7 } else { 8 };
        }
    };

    assert_eq!(block_on(computation), Ok(7));
}
