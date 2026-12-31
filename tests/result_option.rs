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
        do! half(a);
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
fn option_bindings_short_circuit_on_none() {
    let demo = option! {
        let! a = half_option(8);
        let! b = half_option(a);
        return a + b;
    };
    assert_eq!(demo, Some(6));

    let none = option! {
        let! a = half_option(3);
        let! b = half_option(a);
        return a + b;
    };
    assert_eq!(none, None);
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
fn builder_macro_supports_option_lowering() {
    let demo = builder! {
        OptionBuilder::new();
        let! a = half_option(8);
        do! half_option(a);
        return a + 1;
    };

    assert_eq!(demo, Some(5));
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
fn option_for_loop_short_circuits_on_none() {
    fn step(value: i32) -> Option<()> {
        if value == 2 {
            None
        } else {
            Some(())
        }
    }

    let demo = option! {
        for! value in [1, 2, 3] {
            do! step(value);
        }
        return 99;
    };

    assert_eq!(demo, None);
}
