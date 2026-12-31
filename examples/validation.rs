//! Reports every invalid field at once: `cargo run --example validation`.

use letbang::{builder, Validation, ValidationBuilder};

fn name(input: &str) -> Validation<String, &'static str> {
    if input.is_empty() {
        Err(vec!["name is empty"])
    } else {
        Ok(input.to_owned())
    }
}

fn age(input: &str) -> Validation<u8, &'static str> {
    input.parse().map_err(|_| vec!["age is not a number"])
}

fn main() {
    for (raw_name, raw_age) in [("Ada", "36"), ("", "old")] {
        let person = builder! {
            ValidationBuilder::new();
            let! name = name(raw_name);
            and! age = age(raw_age);
            return (name, age);
        };

        match person {
            Ok((name, age)) => println!("{name} is {age}"),
            Err(errors) => println!("invalid: {}", errors.join(", ")),
        }
    }
}
