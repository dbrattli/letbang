use std::cell::Cell;

use letbang::{builder, option, OptionBuilder};

fn half_option(x: i32) -> Option<i32> {
    if x % 2 == 0 {
        Some(x / 2)
    } else {
        None
    }
}

fn option_step(value: i32, visited: &Cell<i32>) -> Option<()> {
    visited.set(visited.get() + 1);
    if value == 2 {
        None
    } else {
        Some(())
    }
}

fn option_decrement(cell: &Cell<u32>) -> Option<()> {
    cell.set(cell.get() - 1);
    Some(())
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
fn builder_macro_supports_option_lowering() {
    let demo = builder! {
        OptionBuilder::new();
        let! a = half_option(8);
        let! _ = half_option(a);
        return a + 1;
    };

    assert_eq!(demo, Some(5));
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

#[test]
fn builder_option_for_loop_short_circuits() {
    let visited = Cell::new(0);
    let visited_ref = &visited;
    let demo = builder! {
        OptionBuilder::new();
        for! value in [1, 2, 3] {
            do! option_step(value, visited_ref);
        }
        return 99;
    };

    assert_eq!(demo, None);
    assert_eq!(visited.get(), 2);
}

#[test]
fn builder_option_while_loop_repeats() {
    let remaining = Cell::new(2);
    let remaining_ref = &remaining;
    let demo = builder! {
        OptionBuilder::new();
        while! remaining_ref.get() > 0 {
            do! option_decrement(remaining_ref);
        }
        return remaining_ref.get();
    };

    assert_eq!(demo, Some(0));
}

#[test]
fn direct_option_loop_supports_nested_loops() {
    let total = Cell::new(0);
    let total_ref = &total;
    let demo = option! {
        for! outer in [1, 2] {
            for! inner in [1, 2] {
                do! {
                    total_ref.set(total_ref.get() + outer * inner);
                    Some(())
                };
            }
        }
        return total.get();
    };

    assert_eq!(demo, Some(9));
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

#[test]
fn builder_option_for_loop_continues_with_the_rest() {
    let total = Cell::new(0);
    let total_ref = &total;
    let demo = builder! {
        OptionBuilder;
        for! value in [1, 2, 3] {
            total_ref.set(total_ref.get() + value);
        }
        return total_ref.get();
    };

    assert_eq!(demo, Some(6));
}
