use std::cell::RefCell;

use letbang::{into_validation, validation, Validation};

fn name(input: &str) -> Result<&str, String> {
    if input.is_empty() {
        Err("name is empty".to_owned())
    } else {
        Ok(input)
    }
}

fn age(input: &str) -> Result<u8, String> {
    input.parse().map_err(|_| format!("{input} is not an age"))
}

fn email(input: &str) -> Validation<&str, String> {
    let mut errors = Vec::new();
    if !input.contains('@') {
        errors.push("email has no @".to_owned());
    }
    if !input.contains('.') {
        errors.push("email has no domain".to_owned());
    }
    if errors.is_empty() {
        Ok(input)
    } else {
        Err(errors)
    }
}

#[test]
fn and_binds_every_value() {
    let person = validation! {
        let! name = name("Ada");
        and! email = email("ada@example.com");
        and! years: u8 = age("36");
        let months = u32::from(years) * 12;
        return (name, email, months);
    };

    assert_eq!(person, Ok(("Ada", "ada@example.com", 432)));
}

#[test]
fn and_collects_single_and_multiple_errors_in_source_order() {
    let person = validation! {
        let! name = name("");
        and! email = email("nope");
        and! age = age("old");
        return (name, email, age);
    };

    assert_eq!(
        person,
        Err(vec![
            "name is empty".to_owned(),
            "email has no @".to_owned(),
            "email has no domain".to_owned(),
            "old is not an age".to_owned(),
        ])
    );
}

#[test]
fn a_failed_group_skips_the_rest() {
    fn should_not_run(_: &str) -> Result<(), String> {
        panic!("a dependent step ran after a failed group")
    }

    let result = validation! {
        let! name = name("");
        and! _age = age("old");
        do! should_not_run(name);
        return ();
    };

    assert_eq!(result.unwrap_err().len(), 2);
}

#[test]
fn the_block_borrows_the_variables_it_uses() {
    let raw_name = String::from("Ada");
    let raw_ages = vec![String::from("36"), String::from("old")];

    let result = validation! {
        let! first = name(&raw_name);
        for! raw_age in &raw_ages {
            let! _name = name(&raw_name);
            and! _age = age(raw_age);
        }
        return first.len();
    };

    assert_eq!(result, Err(vec!["old is not an age".to_owned()]));
    assert_eq!((raw_name.len(), raw_ages.len()), (3, 2));
}

#[test]
fn blocks_can_be_nested() {
    let contact = |raw_email, raw_age| -> Validation<_, String> {
        validation! {
            let! email = email(raw_email);
            and! age = age(raw_age);
            return (email, age);
        }
    };
    let person = validation! {
        let! name = name("");
        and! contact = contact("ada@example.com", "old");
        return (name, contact);
    };

    assert_eq!(
        person,
        Err(vec![
            "name is empty".to_owned(),
            "old is not an age".to_owned()
        ])
    );
}

#[test]
fn return_bang_accepts_a_plain_result() {
    let single: Validation<u8, String> = validation! { return! age("old"); };
    assert_eq!(single, Err(vec!["old is not an age".to_owned()]));

    let several: Validation<&str, String> = validation! { return! email("nope"); };
    assert_eq!(several.unwrap_err().len(), 2);
}

#[test]
fn into_validation_accepts_one_error_or_several() {
    fn adult(input: &str) -> Validation<u8, String> {
        let age = into_validation(age(input))?;
        if age < 18 {
            return Err(vec![format!("{age} is too young")]);
        }
        Ok(age)
    }

    assert_eq!(adult("36"), Ok(36));
    assert_eq!(adult("old"), Err(vec!["old is not an age".to_owned()]));
    assert_eq!(adult("7"), Err(vec!["7 is too young".to_owned()]));

    let several: Validation<&str, String> = into_validation(email("nope"));
    assert_eq!(several, email("nope"));
}

#[test]
fn into_validation_accepts_a_validation_before_a_question_mark() {
    fn domain(input: &str) -> Validation<&str, String> {
        let email = into_validation(email(input))?;
        Ok(email.split('@').next_back().unwrap_or_default())
    }

    assert_eq!(domain("ada@example.com"), Ok("example.com"));
    assert_eq!(domain("nope"), email("nope"));
}

#[test]
fn a_try_handler_receives_every_error() {
    let recovered: Validation<usize, String> = validation! {
        try! {
            let! name = name("");
            and! age = age("old");
            return name.len() + usize::from(age);
        } with errors => {
            return errors.len();
        }
    };

    assert_eq!(recovered, Ok(2));
}

#[test]
fn steps_in_a_group_drop_their_temporaries_in_turn() {
    fn increment(value: &mut i32) -> Result<i32, String> {
        *value += 1;
        Ok(*value)
    }

    let counter = RefCell::new(0);
    let values = validation! {
        let! a = increment(&mut counter.borrow_mut());
        and! b = increment(&mut counter.borrow_mut());
        and! c = increment(&mut counter.borrow_mut());
        return [a, b, c];
    };

    assert_eq!(values, Ok([1, 2, 3]));
}
