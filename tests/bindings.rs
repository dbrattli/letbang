//! Plain `let` and type annotations, in both lowering strategies.

use letbang::{builder, option, result, ResultBuilder, State, StateBuilder, ValidationBuilder};

fn parse<T: std::str::FromStr>(input: &str) -> Result<T, String> {
    input.parse().map_err(|_| format!("cannot parse {input}"))
}

#[test]
fn direct_blocks_support_plain_let() {
    let value = result! {
        let raw = "4";
        let! a: i32 = parse(raw);
        let (mut doubled, one) = (a * 2, 1);
        let total: i64 = { doubled += one; doubled.into() };
        return total;
    };
    assert_eq!(value, Ok(9));

    let value = option! {
        let! a = Some(1);
        let b = a + 1;
        return a + b;
    };
    assert_eq!(value, Some(3));
}

#[test]
fn builder_blocks_support_plain_let() {
    let value = builder! {
        ResultBuilder::<String>::new();
        let raw = "4";
        let! a: i32 = parse(raw);
        let (mut doubled, one) = (a * 2, 1);
        let total: i64 = { doubled += one; doubled.into() };
        return total;
    };

    assert_eq!(value, Ok(9));
}

#[test]
fn plain_let_can_shadow_earlier_bindings() {
    let value = builder! {
        ResultBuilder::<String>::new();
        let! a: i32 = parse("4");
        let a = a + 1;
        let! a: i32 = Ok(a * 2);
        return a;
    };

    assert_eq!(value, Ok(10));
}

#[test]
fn plain_let_works_in_loops_and_try() {
    let direct = result! {
        for! raw in ["1", "x"] {
            let trimmed = raw.trim();
            let! _number: u8 = parse(trimmed);
        }
        return 0;
    };
    assert_eq!(direct, Err("cannot parse x".to_owned()));

    let recovered = builder! {
        ResultBuilder::<String>::new();
        for! raw in ["1", "2"] {
            let trimmed = raw.trim();
            let! _number: u8 = parse(trimmed);
            let _unused = trimmed;
        }
        try! {
            let raw = "x";
            let! number: usize = parse(raw);
            return number;
        } with error => {
            let length = error.len();
            return length;
        }
    };
    assert_eq!(recovered, Ok(14));
}

#[test]
fn plain_let_is_as_lazy_as_the_step_it_follows() {
    let computation = builder! {
        StateBuilder::<i32>::new();
        let! state = State::new(|state: i32| (state, state + 1));
        let doubled = state * 2;
        return doubled;
    };

    assert_eq!(computation.run(5), (10, 6));
}

#[test]
fn and_groups_support_annotations_on_any_binding() {
    let parse_all = |a: &'static str| {
        builder! {
            ValidationBuilder::<String>::new();
            let! a: u8 = parse(a);
            and! b = parse::<i32>("2");
            and! c: i64 = parse("3");
            let sum = i64::from(a) + i64::from(b) + c;
            return sum;
        }
    };

    assert_eq!(parse_all("1"), Ok(6));
    assert_eq!(parse_all("x"), Err(vec!["cannot parse x".to_owned()]));
}

#[test]
fn direct_loops_can_follow_a_binding() {
    let value = result! {
        let! numbers = Ok::<_, String>(["1", "2"]);
        for! raw in numbers {
            do! parse::<i32>(raw);
        }
        while! false {}
        return numbers.len();
    };
    assert_eq!(value, Ok(2));

    let value = option! {
        do! Some(());
        for! step in [Some(1), None] {
            do! step;
        }
        return 1;
    };
    assert_eq!(value, None);
}
