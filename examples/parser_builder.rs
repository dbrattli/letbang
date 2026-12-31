//! Writing a builder: steps that parse text, by implementing `Builder`.
//!
//! Run it with `cargo run --example parser_builder`.

use std::fmt;
use std::marker::PhantomData;

use letbang::{builder, Builder};

/// Parses exactly `expected`.
fn token<'a>(expected: &'static str) -> Parser<'a, ()> {
    Parser::new(move |input: &'a str| match input.strip_prefix(expected) {
        Some(remaining) => Ok(((), remaining)),
        None => Err(ParseError::new(format!("expected `{expected}`"))),
    })
}

/// Parses an unsigned number.
fn number<'a>() -> Parser<'a, u32> {
    Parser::new(|input: &'a str| {
        let end = input
            .find(|character: char| !character.is_ascii_digit())
            .unwrap_or(input.len());
        let (digits, remaining) = input.split_at(end);
        match digits.parse() {
            Ok(number) => Ok((number, remaining)),
            Err(_) => Err(ParseError::new("expected a number")),
        }
    })
}

/// Parses a version such as `v1.2`.
fn version<'a>() -> Parser<'a, (u32, u32)> {
    builder! {
        ParserBuilder::new();
        do! token("v");
        let! major = number();
        do! token(".");
        let! minor = number();
        return (major, minor);
    }
}

/// Parses one or more repetitions.
fn one_or_more<'a, T: 'a>(item: fn() -> Parser<'a, T>) -> Parser<'a, Vec<T>> {
    builder! {
        ParserBuilder::new();
        let! first = item();
        let! rest = zero_or_more(item);
        let mut items = vec![first];
        items.extend(rest);
        return items;
    }
}

/// Parses as many repetitions as there are. Each `yield` is an alternative, tried if
/// the ones before it fail.
fn zero_or_more<'a, T: 'a>(item: fn() -> Parser<'a, T>) -> Parser<'a, Vec<T>> {
    builder! {
        ParserBuilder::new();
        yield! one_or_more(item);
        yield Vec::new();
    }
}

/// Parses a number after a dot, such as `.2`.
fn dotted_number<'a>() -> Parser<'a, u32> {
    builder! {
        ParserBuilder::new();
        do! token(".");
        return! number();
    }
}

fn main() {
    for input in ["v1.2-beta", "v1-2"] {
        match version().parse(input) {
            Ok((version, remaining)) => println!("{input}: {version:?}, then {remaining:?}"),
            Err(error) => println!("{input}: {error}"),
        }
    }

    match zero_or_more(dotted_number).parse(".1.2.3!") {
        Ok((numbers, remaining)) => println!("{numbers:?}, then {remaining:?}"),
        Err(error) => println!("{error}"),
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
///
/// It is lazy: a delayed block is itself a parser, which starts the block when it
/// is given input, so `run` has nothing left to do.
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

/// Alternatives, which the `Builder` trait does not cover.
impl<'a> ParserBuilder<'a> {
    /// `yield value;`
    fn yield_<T: 'a>(self, value: T) -> Parser<'a, T> {
        self.return_(value)
    }

    /// `yield! parser;`
    fn yield_from<T>(self, parser: Parser<'a, T>) -> Parser<'a, T> {
        parser
    }

    /// Tries `second` on the same input if `first` fails.
    fn combine<T: 'a>(self, first: Parser<'a, T>, second: Parser<'a, T>) -> Parser<'a, T> {
        Parser::new(move |input| first.parse(input).or_else(|_| second.parse(input)))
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
    type Deferred<T: 'a> = Parser<'a, T>;
    type Error = ParseError;

    fn try_with<T: 'a, F>(self, body: Self::Deferred<T>, f: F) -> Self::Computation<T>
    where
        F: FnOnce(ParseError) -> Parser<'a, T> + 'a,
    {
        Parser::new(move |input| match body.parse(input) {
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
        Parser::new(move |input| f().parse(input))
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

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    #[test]
    fn steps_consume_input_in_order() {
        assert_eq!(version().parse("v1.20!"), Ok(((1, 20), "!")));
    }

    #[test]
    fn alternatives_are_tried_in_order() {
        let numbers = |input| zero_or_more(dotted_number).parse(input);

        assert_eq!(numbers(".1.2.3!"), Ok((vec![1, 2, 3], "!")));
        assert_eq!(numbers("!"), Ok((vec![], "!")));
        assert_eq!(numbers(".1.x"), Ok((vec![1], ".x")));
        assert!(one_or_more(dotted_number).parse("!").is_err());
    }

    #[test]
    fn an_error_skips_later_steps() {
        let parser = builder! {
            ParserBuilder::new();
            do! token("v");
            let! value = Parser::new(|_| -> ParseResult<u32> {
                panic!("a parser after the error was invoked")
            });
            return value;
        };

        assert_eq!(parser.parse("1.2"), Err(ParseError::new("expected `v`")));
    }

    #[test]
    fn nothing_runs_before_parsing() {
        let steps = Cell::new(0);
        let steps = &steps;
        let counted_number = move || {
            steps.set(steps.get() + 1);
            number()
        };
        let parser = builder! {
            ParserBuilder::new();
            let! major = counted_number();
            do! token(".");
            try! {
                let! minor = counted_number();
                return (major, minor);
            } with _error => {
                return (major, 0);
            }
        };

        assert_eq!(steps.get(), 0);
        assert_eq!(parser.parse("1.2"), Ok(((1, 2), "")));
        assert_eq!(steps.get(), 2);
    }

    #[test]
    fn a_protected_body_does_not_run_before_parsing() {
        let started = Cell::new(false);
        let started = &started;
        let protected = move || {
            started.set(true);
            number()
        };
        let parser = builder! {
            ParserBuilder::new();
            try! {
                let! value = protected();
                return value;
            } with _error => {
                return 0;
            }
        };

        assert!(!started.get());
        assert_eq!(parser.parse("x"), Ok((0, "x")));
        assert!(started.get());
    }

    #[test]
    fn for_loop_consumes_input() {
        let parser = || {
            builder! {
                ParserBuilder::new();
                for! expected in ["a", "b"] {
                    do! token(expected);
                }
                return ();
            }
        };

        assert_eq!(parser().parse("ab!"), Ok(((), "!")));
        assert!(parser().parse("ax").is_err());
    }

    #[test]
    fn while_loop_consumes_input() {
        let remaining = Cell::new(2);
        let remaining = &remaining;
        let parser = builder! {
            ParserBuilder::new();
            while! remaining.get() > 0 {
                do! token("a");
                let _ = { remaining.set(remaining.get() - 1); };
            }
            return ();
        };

        assert_eq!(parser.parse("aaa"), Ok(((), "a")));
    }

    #[test]
    fn try_handler_restarts_from_the_original_input() {
        let parser = || {
            builder! {
                ParserBuilder::new();
                try! {
                    let! version = version();
                    return version;
                } with _error => {
                    do! token("v");
                    let! major = number();
                    return (major, 0);
                }
            }
        };

        assert_eq!(parser().parse("v1.2"), Ok(((1, 2), "")));
        assert_eq!(parser().parse("v3!"), Ok(((3, 0), "!")));
    }
}
