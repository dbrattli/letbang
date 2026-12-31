use letbang::{builder, ParseError, Parser, ParserBuilder, State, StateBuilder};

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
