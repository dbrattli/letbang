//! Writing a builder: steps that thread state, by implementing `Builder`.
//!
//! Run it with `cargo run --example state_builder`.

use std::convert::Infallible;
use std::marker::PhantomData;

use letbang::{builder, Builder};

const FIRST_ID: u32 = 7;

/// Returns the next free identifier, and adds one to the state.
fn next_id<'a>() -> State<'a, u32, u32> {
    State::new(|id| (id, id + 1))
}

fn main() {
    let labels = builder! {
        StateBuilder::<u32>::new();
        let! first = next_id();
        let! second = next_id();
        return [format!("node-{first}"), format!("node-{second}")];
    };

    // Nothing has happened yet. Running it supplies the initial state.
    let (labels, next) = labels.run(FIRST_ID);
    println!("{labels:?}, next id is {next}");
}

/// A lazy, single-use state computation.
///
/// Running a `State` consumes the initial state and returns both the computed
/// value and the updated state. The transition is `FnOnce`, so a computation
/// can be run only once.
pub struct State<'a, S, A> {
    transition: Box<dyn FnOnce(S) -> (A, S) + 'a>,
}

impl<'a, S, A> State<'a, S, A> {
    pub fn new<F>(transition: F) -> Self
    where
        F: FnOnce(S) -> (A, S) + 'a,
    {
        Self {
            transition: Box::new(transition),
        }
    }

    pub fn run(self, state: S) -> (A, S) {
        (self.transition)(state)
    }
}

/// A builder for `State` computations.
///
/// It is lazy: a delayed block is itself a `State`, which starts the block when it
/// is given one, so `run` has nothing left to do.
pub struct StateBuilder<'a, S> {
    marker: PhantomData<&'a S>,
}

impl<'a, S> StateBuilder<'a, S> {
    pub fn new() -> Self {
        Self {
            marker: PhantomData,
        }
    }
}

impl<'a, S> Copy for StateBuilder<'a, S> {}

impl<'a, S> Clone for StateBuilder<'a, S> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<'a, S> Default for StateBuilder<'a, S> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a, S: 'a> Builder<'a> for StateBuilder<'a, S> {
    type Computation<T: 'a> = State<'a, S, T>;
    type Deferred<T: 'a> = State<'a, S, T>;
    type Error = Infallible;

    fn try_with<T: 'a, F>(self, body: Self::Deferred<T>, _f: F) -> Self::Computation<T>
    where
        F: FnOnce(Infallible) -> State<'a, S, T> + 'a,
    {
        body
    }

    fn bind<T: 'a, U: 'a, F>(self, computation: Self::Computation<T>, f: F) -> Self::Computation<U>
    where
        F: FnOnce(T) -> Self::Computation<U> + 'a,
    {
        State::new(move |state| {
            let (value, state) = computation.run(state);
            f(value).run(state)
        })
    }

    fn return_<T>(self, value: T) -> Self::Computation<T>
    where
        T: 'a,
    {
        State::new(move |state| (value, state))
    }

    fn delay<T: 'a, F>(self, f: F) -> Self::Deferred<T>
    where
        F: FnOnce() -> Self::Computation<T> + 'a,
    {
        State::new(move |state| f().run(state))
    }

    fn run<T: 'a>(self, deferred: Self::Deferred<T>) -> Self::Computation<T> {
        deferred
    }

    fn for_<I, F>(self, iterable: I, f: F) -> Self::Computation<()>
    where
        I: IntoIterator + 'a,
        I::Item: 'a,
        F: FnMut(I::Item) -> Self::Computation<()> + 'a,
    {
        State::new(move |mut state| {
            let mut f = f;
            for item in iterable {
                let (_, next) = f(item).run(state);
                state = next;
            }
            ((), state)
        })
    }

    fn while_<C, F>(self, condition: C, f: F) -> Self::Computation<()>
    where
        C: FnMut() -> bool + 'a,
        F: FnMut() -> Self::Computation<()> + 'a,
    {
        State::new(move |mut state| {
            let mut condition = condition;
            let mut f = f;
            while condition() {
                let (_, next) = f().run(state);
                state = next;
            }
            ((), state)
        })
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn threads_state_through_bindings() {
        let computation = builder! {
            StateBuilder::<i32>::new();
            let! a = State::new(|state: i32| (state + 1, state + 1));
            let! b = State::new(|state: i32| (state * 2, state * 2));
            return a + b;
        };

        assert_eq!(computation.run(3), (12, 8));
    }

    #[test]
    fn supports_borrowed_captures() {
        let label = String::from("value");
        let computation = builder! {
            StateBuilder::<i32>::new();
            let! value = State::new(|state: i32| (state, state));
            return format!("{label}: {value}");
        };

        assert_eq!(computation.run(7), ("value: 7".to_string(), 7));
    }

    #[test]
    fn for_loop_threads_state() {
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
    fn while_loop_threads_state() {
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
    fn try_with_passes_through_infallible_computation() {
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

    #[test]
    fn nothing_runs_before_the_state_is_supplied() {
        let started = Cell::new(false);
        let started = &started;
        let first = move || {
            started.set(true);
            next_id()
        };
        let computation = builder! {
            StateBuilder::<u32>::new();
            let! id = first();
            return id;
        };

        assert!(!started.get());
        assert_eq!(computation.run(FIRST_ID), (FIRST_ID, FIRST_ID + 1));
        assert!(started.get());
    }
}
