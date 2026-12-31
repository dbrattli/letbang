//! Computations that thread state, and their builder.

use std::convert::Infallible;
use std::marker::PhantomData;

use crate::builder::{Builder, DeferredComputation};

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
    type Deferred<T: 'a> = DeferredComputation<'a, State<'a, S, T>>;
    type Error = Infallible;

    fn try_with<T: 'a, F>(self, computation: Self::Computation<T>, _f: F) -> Self::Computation<T>
    where
        F: FnOnce(Infallible) -> State<'a, S, T> + 'a,
    {
        computation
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
        Box::new(f)
    }

    fn run<T: 'a>(self, deferred: Self::Deferred<T>) -> Self::Computation<T> {
        deferred()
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
