use std::cell::RefCell;

use letbang::{builder, Validation, ValidationBuilder};

#[derive(Debug, PartialEq)]
struct Signup {
    name: String,
    email: String,
    age: u8,
}

fn name(input: &str) -> Validation<String, &'static str> {
    if input.is_empty() {
        Err(vec!["name is empty"])
    } else {
        Ok(input.to_owned())
    }
}

fn email(input: &str) -> Validation<String, &'static str> {
    if input.contains('@') {
        Ok(input.to_owned())
    } else {
        Err(vec!["email has no @"])
    }
}

fn age(input: &str) -> Validation<u8, &'static str> {
    input.parse().map_err(|_| vec!["age is not a number"])
}

struct RawSignup {
    name: &'static str,
    email: &'static str,
    age: &'static str,
}

fn signup(raw: RawSignup) -> Validation<Signup, &'static str> {
    builder! {
        ValidationBuilder::new();
        let! name = name(raw.name);
        and! email = email(raw.email);
        and! age = age(raw.age);
        return Signup { name, email, age };
    }
}

#[test]
fn and_binds_every_value_on_success() {
    assert_eq!(
        signup(RawSignup {
            name: "Ada",
            email: "ada@example.com",
            age: "36"
        }),
        Ok(Signup {
            name: "Ada".to_owned(),
            email: "ada@example.com".to_owned(),
            age: 36,
        })
    );
}

#[test]
fn and_accumulates_errors_in_source_order() {
    assert_eq!(
        signup(RawSignup {
            name: "",
            email: "nope",
            age: "old"
        }),
        Err(vec![
            "name is empty",
            "email has no @",
            "age is not a number"
        ])
    );
    assert_eq!(
        signup(RawSignup {
            name: "",
            email: "ada@example.com",
            age: "old"
        }),
        Err(vec!["name is empty", "age is not a number"])
    );
}

#[test]
fn and_evaluates_computations_in_source_order() {
    let visited = RefCell::new(Vec::new());
    let visit = |step: i32| -> Validation<i32, &str> {
        visited.borrow_mut().push(step);
        Ok(step)
    };

    let value = builder! {
        ValidationBuilder::new();
        let! a = visit(1);
        and! b = visit(2);
        and! c = visit(3);
        return (a, b, c);
    };

    assert_eq!(value, Ok((1, 2, 3)));
    assert_eq!(*visited.borrow(), [1, 2, 3]);
}

#[test]
fn a_later_let_only_runs_after_the_group_succeeds() {
    fn should_not_run(_: String) -> Validation<(), &'static str> {
        panic!("a dependent step ran after a failed group")
    }

    let value = builder! {
        ValidationBuilder::new();
        let! name = name("");
        and! _email = email("nope");
        let! _registered = should_not_run(name);
        return ();
    };

    assert_eq!(value, Err(vec!["name is empty", "email has no @"]));
}

#[test]
fn and_supports_patterns_and_loop_bodies() {
    let value = builder! {
        ValidationBuilder::new();
        for! (raw_name, raw_email) in [("Ada", "ada@example.com"), ("", "nope")] {
            let! _name = name(raw_name);
            and! _email = email(raw_email);
        }
        let! (a, b) = Ok((1, 2));
        and! [c, d] = Ok([3, 4]);
        return a + b + c + d;
    };

    assert_eq!(value, Err(vec!["name is empty", "email has no @"]));
}
