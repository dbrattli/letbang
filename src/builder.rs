//! Builder abstractions used to explore continuation-passing lowering.
//!
//! The `builder!` macro is deliberately separate from the direct `result!`
//! and `option!` macros. This makes it possible to compare the two approaches
//! without making the direct macros depend on a general builder design.

use std::fmt;
use std::marker::PhantomData;

/// A deferred computation that can be invoked once by `run`.
pub type DeferredComputation<'a, C> = Box<dyn FnOnce() -> C + 'a>;

/// A minimal monadic builder interface.
///
/// `Computation<T>` is the builder's representation of a computation producing
/// a `T`. The lifetime parameter allows computations such as `State` to capture
/// borrowed values. Builders are `Copy` so the macro can duplicate them into
/// nested `move` closures. `Delay` and `Run` provide basic deferred execution.
pub trait Builder<'a>: Copy {
    type Computation<T>
    where
        T: 'a;

    type Deferred<T>
    where
        T: 'a;

    /// The error channel handled by `try_with`. Infallible builders use
    /// `std::convert::Infallible`.
    type Error: 'a;

    fn bind<T: 'a, U: 'a, F>(self, computation: Self::Computation<T>, f: F) -> Self::Computation<U>
    where
        F: FnOnce(T) -> Self::Computation<U> + 'a;

    fn return_<T>(self, value: T) -> Self::Computation<T>
    where
        T: 'a;

    fn delay<T: 'a, F>(self, f: F) -> Self::Deferred<T>
    where
        F: FnOnce() -> Self::Computation<T> + 'a;

    fn run<T: 'a>(self, deferred: Self::Deferred<T>) -> Self::Computation<T>;

    /// Runs `f` when `computation` fails, or returns its successful value.
    fn try_with<T: 'a, F>(self, computation: Self::Computation<T>, f: F) -> Self::Computation<T>
    where
        F: FnOnce(Self::Error) -> Self::Computation<T> + 'a;

    fn for_<I, F>(self, iterable: I, f: F) -> Self::Computation<()>
    where
        I: IntoIterator + 'a,
        I::Item: 'a,
        F: FnMut(I::Item) -> Self::Computation<()> + 'a;

    fn while_<C, F>(self, condition: C, f: F) -> Self::Computation<()>
    where
        C: FnMut() -> bool + 'a,
        F: FnMut() -> Self::Computation<()> + 'a;
}

/// A builder that can combine independent computations, enabling `and!`.
///
/// This is separate from `Builder` so that `and!` is a compile error for
/// builders that would otherwise silently run its bindings in sequence.
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not support `and!`",
    label = "this builder cannot merge independent computations",
    note = "use separate `let!` bindings, or a builder implementing `MergeBuilder`"
)]
pub trait MergeBuilder<'a>: Builder<'a> {
    /// Combines two computations, neither of which depends on the other's value.
    fn merge<T: 'a, U: 'a>(
        self,
        left: Self::Computation<T>,
        right: Self::Computation<U>,
    ) -> Self::Computation<(T, U)>;
}

/// A builder for `Result<T, E>` computations.
pub struct ResultBuilder<E> {
    marker: PhantomData<fn() -> E>,
}

impl<E> ResultBuilder<E> {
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

    fn try_with<T: 'a, F>(self, computation: Self::Computation<T>, f: F) -> Self::Computation<T>
    where
        F: FnOnce(E) -> Result<T, E> + 'a,
    {
        computation.or_else(f)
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

/// An error produced by a `Parser`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    message: String,
}

impl ParseError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl std::error::Error for ParseError {}

/// The result of parsing a borrowed string input.
pub type ParseResult<'a, A> = Result<(A, &'a str), ParseError>;

/// A lazy, single-use parser for borrowed string input.
///
/// A successful parse returns `(value, remaining_input)`. A failed parse
/// returns a `ParseError` and does not invoke the rest of the computation.
pub struct Parser<'a, A> {
    parser: Box<dyn FnOnce(&'a str) -> ParseResult<'a, A> + 'a>,
}

impl<'a, A> Parser<'a, A> {
    pub fn new<F>(parser: F) -> Self
    where
        F: FnOnce(&'a str) -> ParseResult<'a, A> + 'a,
    {
        Self {
            parser: Box::new(parser),
        }
    }

    pub fn parse(self, input: &'a str) -> ParseResult<'a, A> {
        (self.parser)(input)
    }
}

/// A builder for `Parser` computations.
pub struct ParserBuilder<'a> {
    marker: PhantomData<&'a str>,
}

impl<'a> ParserBuilder<'a> {
    pub fn new() -> Self {
        Self {
            marker: PhantomData,
        }
    }
}

impl<'a> Copy for ParserBuilder<'a> {}

impl<'a> Clone for ParserBuilder<'a> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<'a> Default for ParserBuilder<'a> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a> Builder<'a> for ParserBuilder<'a> {
    type Computation<T: 'a> = Parser<'a, T>;
    type Deferred<T: 'a> = DeferredComputation<'a, Parser<'a, T>>;
    type Error = ParseError;

    fn try_with<T: 'a, F>(self, computation: Self::Computation<T>, f: F) -> Self::Computation<T>
    where
        F: FnOnce(ParseError) -> Parser<'a, T> + 'a,
    {
        Parser::new(move |input| match computation.parse(input) {
            Ok((value, remaining)) => Ok((value, remaining)),
            Err(error) => f(error).parse(input),
        })
    }

    fn bind<T: 'a, U: 'a, F>(self, computation: Self::Computation<T>, f: F) -> Self::Computation<U>
    where
        F: FnOnce(T) -> Self::Computation<U> + 'a,
    {
        Parser::new(move |input| {
            let (value, remaining) = computation.parse(input)?;
            f(value).parse(remaining)
        })
    }

    fn return_<T>(self, value: T) -> Self::Computation<T>
    where
        T: 'a,
    {
        Parser::new(move |input| Ok((value, input)))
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
        Parser::new(move |input| {
            let mut remaining = input;
            let mut f = f;
            for item in iterable {
                let (_, next) = f(item).parse(remaining)?;
                remaining = next;
            }
            Ok(((), remaining))
        })
    }

    fn while_<C, F>(self, condition: C, f: F) -> Self::Computation<()>
    where
        C: FnMut() -> bool + 'a,
        F: FnMut() -> Self::Computation<()> + 'a,
    {
        Parser::new(move |input| {
            let mut remaining = input;
            let mut condition = condition;
            let mut f = f;
            while condition() {
                let (_, next) = f().parse(remaining)?;
                remaining = next;
            }
            Ok(((), remaining))
        })
    }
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
    type Error = std::convert::Infallible;

    fn try_with<T: 'a, F>(self, computation: Self::Computation<T>, _f: F) -> Self::Computation<T>
    where
        F: FnOnce(std::convert::Infallible) -> State<'a, S, T> + 'a,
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
