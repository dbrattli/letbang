use letbang::{builder, ParseError, Parser, ParserBuilder, State, StateBuilder};

#[test]
fn state_try_with_passes_through_infallible_computation() {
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
