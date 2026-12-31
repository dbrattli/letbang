use std::cell::RefCell;

use letbang::{builder, Validation, ValidationBuilder};

#[derive(Debug, PartialEq)]
struct Signup {
    name: String,
    email: String,
    age: u8,
}

fn name(input: &str) -> Result<String, &'static str> {
    if input.is_empty() {
        Err("name is empty")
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
        ValidationBuilder::<&str>::new();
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
        let! (a, b) = Ok::<_, &str>((1, 2));
        and! [c, d] = Ok::<_, &str>([3, 4]);
        return a + b + c + d;
    };

    assert_eq!(value, Err(vec!["name is empty", "email has no @"]));
}

#[test]
fn plain_results_work_in_let_and_do() {
    fn check(value: i32) -> Result<i32, String> {
        if value > 0 {
            Ok(value)
        } else {
            Err(format!("{value} is not positive"))
        }
    }

    let validate = |value: i32| {
        builder! {
            ValidationBuilder::new();
            let! checked = check(value);
            do! check(value - 5);
            return checked;
        }
    };

    assert_eq!(validate(6), Ok(6));
    assert_eq!(validate(0), Err(vec!["0 is not positive".to_owned()]));
    assert_eq!(validate(3), Err(vec!["-2 is not positive".to_owned()]));
}

#[test]
fn nested_validations_are_flattened() {
    let contact = builder! {
        ValidationBuilder::<&str>::new();
        let! email = email("nope");
        and! age = age("old");
        return (email, age);
    };
    let person = builder! {
        ValidationBuilder::<&str>::new();
        let! name = name("");
        and! contact = contact;
        return (name, contact);
    };

    assert_eq!(
        person,
        Err(vec![
            "name is empty",
            "email has no @",
            "age is not a number"
        ])
    );
}
