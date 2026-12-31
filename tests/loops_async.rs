use std::cell::Cell;

use futures::executor::block_on;
use letbang::{builder, AsyncResult, AsyncResultBuilder};

fn async_step<'a>(value: i32, visited: &'a Cell<i32>) -> AsyncResult<'a, (), &'static str> {
    Box::pin(async move {
        visited.set(visited.get() + 1);
        if value == 2 {
            Err("stop")
        } else {
            Ok(())
        }
    })
}

fn async_decrement<'a>(remaining: &'a Cell<u32>) -> AsyncResult<'a, (), &'static str> {
    Box::pin(async move {
        remaining.set(remaining.get() - 1);
        Ok(())
    })
}

#[test]
fn async_result_builder_while_loop_repeats() {
    let remaining = Cell::new(2);
    let remaining_ref = &remaining;
    let computation = builder! {
        AsyncResultBuilder::<&str>::new();
        while! remaining_ref.get() > 0 {
            do! async_decrement(remaining_ref);
        }
        return 99;
    };

    assert_eq!(block_on(computation), Ok(99));
    assert_eq!(remaining.get(), 0);
}

#[test]
fn async_result_builder_for_loop_short_circuits() {
    let visited = Cell::new(0);
    let visited_ref = &visited;
    let computation = builder! {
        AsyncResultBuilder::<&str>::new();
        for! value in [1, 2, 3] {
            do! async_step(value, visited_ref);
        }
        return 99;
    };

    assert_eq!(block_on(computation), Err("stop"));
    assert_eq!(visited.get(), 2);
}
