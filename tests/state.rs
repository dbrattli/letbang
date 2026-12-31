use std::cell::Cell;

use letbang::{builder, State, StateBuilder};

#[test]
fn state_builder_threads_state_through_bindings() {
    let computation = builder! {
        StateBuilder::<i32>::new();
        let! a = State::new(|state: i32| (state + 1, state + 1));
        let! b = State::new(|state: i32| (state * 2, state * 2));
        return a + b;
    };

    assert_eq!(computation.run(3), (12, 8));
}

#[test]
fn state_builder_supports_borrowed_captures() {
    let label = String::from("value");
    let computation = builder! {
        StateBuilder::<i32>::new();
        let! value = State::new(|state: i32| (state, state));
        return format!("{label}: {value}");
    };

    assert_eq!(computation.run(7), ("value: 7".to_string(), 7));
}

#[test]
fn state_builder_for_loop_threads_state() {
    let computation = builder! {
        StateBuilder::<i32>::new();
        for! value in [1, 2, 3] {
            let! _next = State::new(move |state: i32| (state + value, state + value));
        }
        let! total = State::new(|state: i32| (state, state));
        return total;
    };

    assert_eq!(computation.run(0), (6, 6));
}

#[test]
fn state_builder_while_loop_threads_state() {
    let remaining = Cell::new(2);
    let remaining_ref = &remaining;
    let computation = builder! {
        StateBuilder::<i32>::new();
        while! remaining_ref.get() > 0 {
            let! _next = State::new(move |state: i32| {
                remaining_ref.set(remaining_ref.get() - 1);
                (state + 1, state + 1)
            });
        }
        let! total = State::new(|state: i32| (state, state));
        return total;
    };

    assert_eq!(computation.run(0), (2, 2));
}

#[test]
fn state_try_with_passes_through_infallible_computation() {
    let computation = builder! {
        StateBuilder::<i32>::new();
        try! {
            let! value = State::new(|state: i32| (state + 1, state + 1));
            return value;
        } with _ => {
            return 0;
        }
    };

    assert_eq!(computation.run(3), (4, 4));
}
