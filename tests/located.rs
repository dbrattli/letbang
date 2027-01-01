use std::error::Error;
use std::fmt::Display;

use futures::executor::block_on;
use letbang::{
    async_validation, at, validate_all, validate_all_async, validation, within, Located,
    PathSegment, Validation,
};

fn required(input: &str) -> Result<&str, String> {
    if input.is_empty() {
        Err("is empty".to_owned())
    } else {
        Ok(input)
    }
}

fn password(input: &str) -> Validation<&str, String> {
    validation! {
        let! () = if input.len() < 8 { Err("is too short".to_owned()) } else { Ok(()) };
        and! () = if input.contains('1') { Ok(()) } else { Err("has no digit".to_owned()) };
        return input;
    }
}

fn address<'a>(city: &'a str, lines: &[&'a str]) -> Validation<(&'a str, usize), Located<String>> {
    validation! {
        let! city = at("city", required(city));
        and! lines = within("lines", validate_all(lines.iter().enumerate(), |(index, line)| {
            at(index, required(line))
        }));
        return (city, lines.len());
    }
}

fn messages<T, E: Display>(outcome: Validation<T, E>) -> Vec<String> {
    let errors = outcome.err().unwrap_or_default();
    errors.iter().map(ToString::to_string).collect()
}

#[test]
fn errors_have_the_full_path_of_nested_input() {
    let person = |name, secret, city, lines: &[&'static str]| -> Validation<_, Located<String>> {
        validation! {
            let! name = at("name", required(name));
            and! _ = at("password", password(secret));
            and! address = within("address", address(city, lines));
            return (name, address);
        }
    };

    assert_eq!(
        person("Ada", "secret123", "London", &["a", "b"]),
        Ok(("Ada", ("London", 2)))
    );
    assert_eq!(
        messages(person("", "abc", "", &["a", "", ""])),
        [
            "name: is empty",
            "password: is too short",
            "password: has no digit",
            "address.city: is empty",
            "address.lines[1]: is empty",
            "address.lines[2]: is empty",
        ]
    );
}

#[test]
fn asynchronous_checks_can_be_located() {
    async fn free(name: &str) -> Result<(), String> {
        match name {
            "ada" => Err("is taken".to_owned()),
            _ => Ok(()),
        }
    }
    let names = ["alan", "ada"];
    let outcome: Validation<_, Located<String>> = block_on(async_validation! {
        let! () = async { at("owner", free("ada").await) };
        and! names = async {
            let names = names.into_iter().enumerate();
            within("names", validate_all_async(names, |(index, name)| async move {
                at(index, free(name).await)
            }).await)
        };
        return names;
    });

    assert_eq!(messages(outcome), ["owner: is taken", "names[1]: is taken"]);
}

#[test]
fn a_path_can_be_inspected() {
    let errors = within("lines".to_owned(), at(2_usize, required(""))).unwrap_err();

    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].error, "is empty");
    assert_eq!(
        errors[0].path.segments(),
        [PathSegment::from("lines"), PathSegment::Index(2)]
    );
}

#[test]
fn an_error_about_the_whole_input_takes_the_path_of_what_contains_it() {
    let mismatch = || Err::<(), _>(vec![Located::whole("passwords differ")]);

    assert_eq!(messages(mismatch()), ["passwords differ"]);
    assert_eq!(
        messages(within("account", mismatch())),
        ["account: passwords differ"]
    );
}

#[test]
fn a_located_error_is_an_error_without_repeating_itself() {
    let errors = at("age", "old".parse::<u8>()).unwrap_err();
    let error: &dyn Error = &errors[0];

    assert_eq!(error.to_string(), "age: invalid digit found in string");
    assert!(error.source().is_none());
}
