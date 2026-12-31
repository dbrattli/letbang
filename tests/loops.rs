use std::cell::Cell;

use letbang::{builder, option, result, OptionBuilder, ResultBuilder};

fn checked_step(value: i32, visited: &Cell<i32>) -> Result<(), &'static str> {
    visited.set(visited.get() + 1);
    if value == 2 {
        Err("stop")
    } else {
        Ok(())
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

fn decrement(cell: &Cell<u32>) -> Result<(), &'static str> {
    cell.set(cell.get() - 1);
    Ok(())
}

fn option_decrement(cell: &Cell<u32>) -> Option<()> {
    cell.set(cell.get() - 1);
    Some(())
}

fn record_result(values: (i32, i32), total: &Cell<i32>) -> Result<(), &'static str> {
    let (outer, inner) = values;
    total.set(total.get() + outer * inner);
    Ok(())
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
