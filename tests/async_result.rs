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

fn async_error() -> AsyncResult<'static, i32, &'static str> {
    Box::pin(async { Err("stop") })
}

fn should_not_run() -> AsyncResult<'static, i32, &'static str> {
    Box::pin(async { panic!("a computation after the error was polled") })
}

#[test]
fn async_result_builder_awaits_bindings() {
    let computation = builder! {
        AsyncResultBuilder::<&str>::new();
        let! a = async_half(8);
        let! b = async_half(a);
        return a + b;
    };

    assert_eq!(block_on(computation), Ok(6));
}

#[test]
fn async_result_builder_short_circuits_on_error() {
    let computation = builder! {
        AsyncResultBuilder::<&str>::new();
        let! a = async_error();
        let! b = should_not_run();
        return a + b;
    };

    assert_eq!(block_on(computation), Err("stop"));
}

#[test]
fn async_result_builder_supports_borrowed_captures() {
    let label = String::from("value");
    let computation = builder! {
        AsyncResultBuilder::<&str>::new();
        let! value = async_half(8);
        return format!("{label}: {value}");
    };

    assert_eq!(block_on(computation), Ok("value: 4".to_string()));
}
