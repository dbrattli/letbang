use std::cell::Cell;

use letbang::{builder, ParseError, Parser, ParserBuilder};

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

fn recovering_parser<'a>() -> Parser<'a, String> {
    builder! {
        ParserBuilder::new();
        try! {
            let! value = Parser::new(|input: &str| {
                if let Some(remaining) = input.strip_prefix("a") {
                    Ok((remaining.to_string(), remaining))
                } else {
                    Err(ParseError::new("expected a"))
                }
            });
            return value;
        } with error => {
            return! Parser::new(move |input: &str| {
                Ok::<_, ParseError>((error.message().to_string(), input))
            });
        }
    }
}

#[test]
fn parser_builder_sequences_parsers_and_returns_remainder() {
    let computation = builder! {
        ParserBuilder::new();
        let! word = Parser::new(|input: &str| {
            if let Some(remaining) = input.strip_prefix("ab") {
                Ok(("ab", remaining))
            } else {
                Err(ParseError::new("expected ab"))
            }
        });
        let! number = Parser::new(|input: &str| {
            let length = input
                .find(|character: char| !character.is_ascii_digit())
                .unwrap_or(input.len());
            if length == 0 {
                Err(ParseError::new("expected digits"))
            } else {
                Ok((&input[..length], &input[length..]))
            }
        });
        return (word, number);
    };

    let (value, remaining) = computation.parse("ab123!").unwrap();
    assert_eq!(value, ("ab", "123"));
    assert_eq!(remaining, "!");
}

#[test]
fn parser_builder_short_circuits_on_error() {
    fn fail(_input: &str) -> Result<(&str, &str), ParseError> {
        Err(ParseError::new("expected ab"))
    }

    fn should_not_run(_input: &str) -> Result<(&str, &str), ParseError> {
        panic!("a parser after the error was invoked")
    }

    let computation = builder! {
        ParserBuilder::new();
        let! _word = Parser::new(fail);
        let! value = Parser::new(should_not_run);
        return value;
    };

    assert_eq!(
        computation.parse("xyz"),
        Err(ParseError::new("expected ab"))
    );
}

#[test]
fn parser_builder_while_loop_consumes_input() {
    let remaining = Cell::new(2);
    let parser = repeated_token_parser(&remaining);

    assert_eq!(parser.parse("aa!").unwrap(), (0, "!"));
    assert_eq!(remaining.get(), 0);
}

#[test]
fn parser_builder_for_loop_consumes_input() {
    assert_eq!(token_parser().parse("ab!").unwrap(), (0, "!"));
    assert!(token_parser().parse("ax").is_err());
}

#[test]
fn parser_try_with_recovers_from_the_original_input() {
    assert_eq!(
        recovering_parser().parse("xyz").unwrap(),
        ("expected a".to_string(), "xyz")
    );
    assert_eq!(
        recovering_parser().parse("a!").unwrap(),
        ("!".to_string(), "!")
    );
}
