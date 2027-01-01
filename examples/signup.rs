//! Handles a signup form with nested input and asynchronous checks:
//! `cargo run --example signup`.
//!
//! The form is checked in two rounds. The first needs only the form itself, and the
//! second asks a store. Each round reports all of its problems, with the field that
//! each is about. Any other failure, such as a store that is down, stops at once.

use std::fmt::{self, Display, Formatter};
use std::future::ready;

use futures::executor::block_on;
use letbang::{
    async_result, async_validation, at, validate_all, validate_all_async, validation, within,
    Located, Validation,
};

/// What the user typed.
struct Form {
    username: &'static str,
    password: &'static str,
    repeated_password: &'static str,
    invites: Vec<Invite>,
}

/// A friend to invite, as typed by the user.
struct Invite {
    name: &'static str,
    email: &'static str,
}

#[derive(Debug, PartialEq)]
enum Problem {
    Empty,
    TooShort,
    NoDigit,
    PasswordsDiffer,
    NotAnEmail,
    Taken,
    AlreadyMember,
}

impl Display for Problem {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Empty => "is empty",
            Self::TooShort => "is too short",
            Self::NoDigit => "has no digit",
            Self::PasswordsDiffer => "the passwords differ",
            Self::NotAnEmail => "is not an email address",
            Self::Taken => "is taken",
            Self::AlreadyMember => "is already a member",
        })
    }
}

/// A value, or every problem with the fields it was made from.
type Checked<T> = Validation<T, Located<Problem>>;

/// A username that is not empty.
#[derive(Debug)]
struct Username(&'static str);

/// Text that looks like an email address.
#[derive(Debug)]
struct Email(&'static str);

/// A form without problems of its own.
#[derive(Debug)]
struct Signup {
    username: Username,
    invites: Vec<Email>,
}

const MIN_PASSWORD_LENGTH: usize = 8;

/// Passes `value` on if it is as it should be.
fn ensure<T>(value: T, is_valid: impl FnOnce(&T) -> bool, problem: Problem) -> Result<T, Problem> {
    if is_valid(&value) {
        Ok(value)
    } else {
        Err(problem)
    }
}

fn username(input: &'static str) -> Result<Username, Problem> {
    ensure(input, |input| !input.is_empty(), Problem::Empty).map(Username)
}

fn email(input: &'static str) -> Result<Email, Problem> {
    ensure(input, |input| input.contains('@'), Problem::NotAnEmail).map(Email)
}

/// Can have several problems, which are all about the same field.
fn strong(password: &str) -> Validation<(), Problem> {
    validation! {
        let! _ = ensure(password, |text| text.len() >= MIN_PASSWORD_LENGTH, Problem::TooShort);
        and! _ = ensure(password, |text| text.contains(|c: char| c.is_ascii_digit()), Problem::NoDigit);
        return ();
    }
}

fn invite(input: &Invite) -> Checked<Email> {
    validation! {
        let! _ = at("name", ensure(input.name, |name| !name.is_empty(), Problem::Empty));
        and! email = at("email", email(input.email));
        return email;
    }
}

/// The first round, which needs only the form.
fn check_form(form: &Form) -> Checked<Signup> {
    let repeated = ensure(
        form.repeated_password,
        |repeated| *repeated == form.password,
        Problem::PasswordsDiffer,
    );
    let invites = || form.invites.iter().enumerate();

    validation! {
        let! username = at("username", username(form.username));
        and! () = at("password", strong(form.password));
        and! _ = repeated.map_err(Located::whole);
        and! invites = within("invites", validate_all(invites(), |(index, input)| {
            within(index, invite(input))
        }));
        return Signup { username, invites };
    }
}

/// The store cannot be reached.
#[derive(Debug, PartialEq)]
struct StoreDown;

/// Stands in for a database.
struct Store {
    usernames: Vec<&'static str>,
    emails: Vec<&'static str>,
    accepts_writes: bool,
}

impl Store {
    async fn free_username<'a>(&self, username: &'a Username) -> Result<&'a Username, Problem> {
        ensure(
            username,
            |name| !self.usernames.contains(&name.0),
            Problem::Taken,
        )
    }

    async fn not_a_member<'a>(&self, email: &'a Email) -> Result<&'a Email, Problem> {
        ensure(
            email,
            |email| !self.emails.contains(&email.0),
            Problem::AlreadyMember,
        )
    }

    async fn save(&self, _signup: &Signup) -> Result<usize, StoreDown> {
        if self.accepts_writes {
            Ok(self.usernames.len() + 1)
        } else {
            Err(StoreDown)
        }
    }
}

/// The second round, which asks the store about everything concurrently.
async fn check_store(store: &Store, signup: &Signup) -> Checked<()> {
    let invites = signup.invites.iter().enumerate();

    async_validation! {
        let! _ = async { at("username", store.free_username(&signup.username).await) };
        and! _ = async {
            let members = validate_all_async(invites, |(index, email)| async move {
                within(index, at("email", store.not_a_member(email).await))
            });
            within("invites", members.await)
        };
        return ();
    }
    .await
}

#[derive(Debug, PartialEq)]
enum SignupError {
    Invalid(Vec<Located<Problem>>),
    Store(StoreDown),
}

impl From<Vec<Located<Problem>>> for SignupError {
    fn from(problems: Vec<Located<Problem>>) -> Self {
        Self::Invalid(problems)
    }
}

impl From<StoreDown> for SignupError {
    fn from(error: StoreDown) -> Self {
        Self::Store(error)
    }
}

/// Returns the number of the new member.
async fn sign_up(store: &Store, form: &Form) -> Result<usize, SignupError> {
    async_result! {
        -> Result<_, SignupError>;
        let! signup = ready(check_form(form));
        do! check_store(store, &signup);
        let! member = store.save(&signup);
        return member;
    }
    .await
}

fn describe(outcome: &Result<usize, SignupError>) -> String {
    match outcome {
        Ok(member) => format!("welcome, member {member}"),
        Err(SignupError::Store(StoreDown)) => "try again later".to_owned(),
        Err(SignupError::Invalid(problems)) => {
            let lines: Vec<_> = problems.iter().map(ToString::to_string).collect();
            lines.join("\n")
        }
    }
}

fn valid_form() -> Form {
    Form {
        username: "grace",
        password: "correct horse 1",
        repeated_password: "correct horse 1",
        invites: vec![Invite {
            name: "Alan",
            email: "alan@example.com",
        }],
    }
}

fn store() -> Store {
    Store {
        usernames: vec!["ada"],
        emails: vec!["ada@example.com"],
        accepts_writes: true,
    }
}

fn main() {
    let invalid = Form {
        username: "",
        password: "secret",
        repeated_password: "secrets",
        invites: vec![Invite {
            name: "",
            email: "nope",
        }],
    };

    for form in [invalid, valid_form()] {
        println!("{}\n", describe(&block_on(sign_up(&store(), &form))));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outcome(store: &Store, form: &Form) -> String {
        describe(&block_on(sign_up(store, form)))
    }

    #[test]
    fn a_valid_form_creates_a_member() {
        assert_eq!(outcome(&store(), &valid_form()), "welcome, member 2");
    }

    #[test]
    fn every_problem_with_the_form_is_reported() {
        let form = Form {
            username: "",
            password: "secret",
            repeated_password: "secrets",
            invites: vec![
                Invite {
                    name: "Alan",
                    email: "alan@example.com",
                },
                Invite {
                    name: "",
                    email: "nope",
                },
            ],
        };

        assert_eq!(
            outcome(&store(), &form),
            "username: is empty\n\
             password: is too short\n\
             password: has no digit\n\
             the passwords differ\n\
             invites[1].name: is empty\n\
             invites[1].email: is not an email address"
        );
    }

    #[test]
    fn every_conflict_with_the_store_is_reported() {
        let form = Form {
            username: "ada",
            invites: vec![Invite {
                name: "Ada",
                email: "ada@example.com",
            }],
            ..valid_form()
        };

        assert_eq!(
            outcome(&store(), &form),
            "username: is taken\ninvites[0].email: is already a member"
        );
    }

    #[test]
    fn a_store_failure_is_not_a_problem_with_the_form() {
        let store = Store {
            accepts_writes: false,
            ..store()
        };

        let outcome = block_on(sign_up(&store, &valid_form()));
        assert_eq!(outcome, Err(SignupError::Store(StoreDown)));
    }
}
