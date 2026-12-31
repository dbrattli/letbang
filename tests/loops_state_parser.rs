use std::cell::Cell;

use letbang::{builder, ParseError, Parser, ParserBuilder, State, StateBuilder};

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

fn repeated_token_parser<'a>(remaining: &'a Cell<u32>) -> Parser<'a, i32> {
    builder! {
        ParserBuilder::new();
        while! remaining.get() > 0 {
            do! Parser::new(move |input: &str| {
                remaining.set(remaining.get() - 1);
                if let Some(rest) = input.strip_prefix("a") {
                    Ok(((), rest))
                } else {
                    Err(ParseError::new("expected token"))
                }
            });
        }
        return 0;
    }
}

#[test]
fn parser_builder_while_loop_consumes_input() {
    let remaining = Cell::new(2);
    let parser = repeated_token_parser(&remaining);

    assert_eq!(parser.parse("aa!").unwrap(), (0, "!"));
    assert_eq!(remaining.get(), 0);
}

fn token_parser<'a>() -> Parser<'a, i32> {
    builder! {
        ParserBuilder::new();
        for! expected in ["a", "b"] {
            do! Parser::new(move |input: &str| {
                if let Some(remaining) = input.strip_prefix(expected) {
                    Ok(((), remaining))
                } else {
                    Err(ParseError::new("expected token"))
                }
            });
        }
        return 0;
    }
}

#[test]
fn parser_builder_for_loop_consumes_input() {
    assert_eq!(token_parser().parse("ab!").unwrap(), (0, "!"));
    assert!(token_parser().parse("ax").is_err());
}
