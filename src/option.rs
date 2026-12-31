//! The `Option` builder.

use crate::builder::{Builder, DeferredComputation};

/// A builder for `Option<T>` computations.
#[derive(Debug, Default, Clone, Copy)]
pub struct OptionBuilder;

impl OptionBuilder {
    pub fn new() -> Self {
        Self
    }
}

impl<'a> Builder<'a> for OptionBuilder {
    type Computation<T: 'a> = Option<T>;
    type Deferred<T: 'a> = DeferredComputation<'a, Option<T>>;
    type Error = ();

    fn try_with<T: 'a, F>(self, computation: Self::Computation<T>, f: F) -> Self::Computation<T>
    where
        F: FnOnce(()) -> Option<T> + 'a,
    {
        match computation {
            Some(value) => Some(value),
            None => f(()),
        }
    }

    fn bind<T: 'a, U: 'a, F>(self, computation: Self::Computation<T>, f: F) -> Self::Computation<U>
    where
        F: FnOnce(T) -> Self::Computation<U> + 'a,
    {
        computation.and_then(f)
    }

    fn return_<T>(self, value: T) -> Self::Computation<T>
    where
        T: 'a,
    {
        Some(value)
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
        let mut f = f;
        for item in iterable {
            f(item)?;
        }
        Some(())
    }

    fn while_<C, F>(self, condition: C, f: F) -> Self::Computation<()>
    where
        C: FnMut() -> bool + 'a,
        F: FnMut() -> Self::Computation<()> + 'a,
    {
        let mut condition = condition;
        let mut f = f;
        while condition() {
            f()?;
        }
        Some(())
    }
}
