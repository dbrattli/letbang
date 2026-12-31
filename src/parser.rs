//! Parsers over borrowed strings, and their builder.

use std::fmt;
use std::marker::PhantomData;

use crate::builder::{Builder, DeferredComputation};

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
