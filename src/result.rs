//! The `Result` builder.

use std::marker::PhantomData;

use crate::builder::{Builder, DeferredComputation};

/// A builder for `Result<T, E>` computations.
pub struct ResultBuilder<E> {
    marker: PhantomData<fn() -> E>,
}

impl<E> ResultBuilder<E> {
    /// Creates a builder for blocks that fail with an `E`.
    pub fn new() -> Self {
        Self {
            marker: PhantomData,
        }
    }
}

impl<E> Copy for ResultBuilder<E> {}

impl<E> Clone for ResultBuilder<E> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<E> Default for ResultBuilder<E> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a, E: 'a> Builder<'a> for ResultBuilder<E> {
    type Computation<T: 'a> = Result<T, E>;
    type Deferred<T: 'a> = DeferredComputation<'a, Result<T, E>>;
    type Error = E;

    fn try_with<T: 'a, F>(self, body: Self::Deferred<T>, f: F) -> Self::Computation<T>
    where
        F: FnOnce(E) -> Result<T, E> + 'a,
    {
        self.run(body).or_else(f)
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
        Ok(value)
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
        Ok(())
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
        Ok(())
    }
}
