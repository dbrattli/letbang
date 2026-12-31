use std::cell::{Cell, RefCell};

use letbang::{builder, result, ResultBuilder};

fn half(x: i32) -> Result<i32, &'static str> {
    if x % 2 == 0 {
        Ok(x / 2)
    } else {
        Err("odd number")
    }
}

fn checked_step(value: i32, visited: &Cell<i32>) -> Result<(), &'static str> {
    visited.set(visited.get() + 1);
    if value == 2 {
        Err("stop")
    } else {
        Ok(())
    }
}

fn decrement(cell: &Cell<u32>) -> Result<(), &'static str> {
    cell.set(cell.get() - 1);
    Ok(())
}

fn record_result(values: (i32, i32), total: &Cell<i32>) -> Result<(), &'static str> {
    let (outer, inner) = values;
    total.set(total.get() + outer * inner);
    Ok(())
}

#[test]
fn result_bindings_are_visible_to_later_expressions() {
    let demo = result! {
        let! a = half(8);
        let! b = half(a);
        return a + b;
    };

    assert_eq!(demo, Ok(6));
}

#[test]
fn result_short_circuits_without_evaluating_later_steps() {
    fn should_not_run() -> Result<i32, &'static str> {
        panic!("a step after Err was evaluated")
    }

    let demo = result! {
        let! a = Err::<i32, _>("stop");
        let! b = should_not_run();
        return a + b;
    };

    assert_eq!(demo, Err("stop"));
}

#[test]
fn result_supports_do_and_return_bang() {
    let with_do = result! {
        let! a = half(8);
        let! _ = half(a);
        return a;
    };
    assert_eq!(with_do, Ok(4));

    let with_return_bang = result! {
        let! a = half(8);
        return! half(a);
    };
    assert_eq!(with_return_bang, Ok(2));
}

#[test]
fn builder_macro_supports_result_lowering() {
    let demo = builder! {
        ResultBuilder::<&str>::new();
        let! a = half(8);
        let! b = half(a);
        return a + b;
    };

    assert_eq!(demo, Ok(6));
}

#[test]
fn builder_macro_supports_return_bang() {
    let demo = builder! {
        ResultBuilder::<&str>::new();
        let! a = half(8);
        return! half(a);
    };

    assert_eq!(demo, Ok(2));
}

#[test]
fn result_supports_pattern_bindings() {
    let pair: Result<(i32, i32), &str> = Ok((2, 3));
    let demo = result! {
        let! (a, b) = pair;
        return a + b;
    };

    assert_eq!(demo, Ok(5));
}

#[test]
fn builder_supports_irrefutable_pattern_bindings() {
    let pair: Result<(i32, i32), &str> = Ok((2, 3));
    let demo = builder! {
        ResultBuilder::<&str>::new();
        let! (a, b) = pair;
        return a + b;
    };

    assert_eq!(demo, Ok(5));
}

#[test]
fn delay_run_defers_until_run() {
    let builder = ResultBuilder::<&str>::new();
    let evaluated = std::cell::Cell::new(false);
    let deferred = letbang::Builder::delay(builder, || {
        evaluated.set(true);
        Ok::<i32, &str>(1)
    });

    assert!(!evaluated.get());
    let result = letbang::Builder::run(builder, deferred);
    assert!(evaluated.get());
    assert_eq!(result, Ok(1));
}

#[test]
fn result_while_loop_repeats_until_condition_is_false() {
    fn decrement(cell: &std::cell::Cell<u32>) -> Result<(), &'static str> {
        cell.set(cell.get() - 1);
        Ok(())
    }

    let remaining = std::cell::Cell::new(3);
    let demo = result! {
        while! remaining.get() > 0 {
            do! decrement(&remaining);
        }
        return remaining.get();
    };

    assert_eq!(demo, Ok(0));
}

#[test]
fn result_for_loop_visits_every_item() {
    fn record(value: i32, total: &std::cell::Cell<i32>) -> Result<(), &'static str> {
        total.set(total.get() + value);
        Ok(())
    }

    let total = std::cell::Cell::new(0);
    let demo = result! {
        for! value in [1, 2, 3] {
            do! record(value, &total);
        }
        return total.get();
    };

    assert_eq!(demo, Ok(6));
}

#[test]
fn direct_result_loop_short_circuits() {
    let visited = Cell::new(0);
    let visited_ref = &visited;
    let demo = result! {
        for! value in [1, 2, 3] {
            do! checked_step(value, visited_ref);
        }
        return 99;
    };

    assert_eq!(demo, Err("stop"));
    assert_eq!(visited.get(), 2);
}

#[test]
fn builder_result_for_loop_short_circuits() {
    let visited = Cell::new(0);
    let visited_ref = &visited;
    let demo = builder! {
        ResultBuilder::<&str>::new();
        for! value in [1, 2, 3] {
            do! checked_step(value, visited_ref);
        }
        return 99;
    };

    assert_eq!(demo, Err("stop"));
    assert_eq!(visited.get(), 2);
}

#[test]
fn builder_result_while_loop_repeats() {
    let remaining = Cell::new(3);
    let remaining_ref = &remaining;
    let demo = builder! {
        ResultBuilder::<&str>::new();
        while! remaining_ref.get() > 0 {
            do! decrement(remaining_ref);
        }
        return remaining_ref.get();
    };

    assert_eq!(demo, Ok(0));
}

#[test]
fn builder_result_loop_supports_nested_loops() {
    let total = Cell::new(0);
    let total_ref = &total;
    let demo = builder! {
        ResultBuilder::<&str>::new();
        for! outer in [1, 2] {
            for! inner in [1, 2] {
                do! record_result((outer, inner), total_ref);
            }
        }
        return total_ref.get();
    };

    assert_eq!(demo, Ok(9));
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
fn result_drops_temporaries_after_each_step() {
    fn increment(value: &mut i32) -> Result<i32, &'static str> {
        *value += 1;
        Ok(*value)
    }

    let counter = RefCell::new(0);
    let sum = result! {
        let! a = increment(&mut counter.borrow_mut());
        let! _ = increment(&mut counter.borrow_mut());
        let! b = increment(&mut counter.borrow_mut());
        return a + b;
    };

    assert_eq!(sum, Ok(4));
}

#[test]
fn result_builders_can_be_shared_and_cloned() {
    // Its error type is not `Clone`, `Copy`, or `Default`.
    #[derive(Debug, PartialEq)]
    struct Failure;

    #[allow(clippy::clone_on_copy)]
    let builders = {
        let builder = ResultBuilder::<Failure>::default();
        [builder, builder.clone()]
    };
    for builder in builders {
        let failed: Result<i32, _> = builder! {
            builder;
            let! value = Err(Failure);
            return value;
        };
        assert_eq!(failed, Err(Failure));
    }
}
