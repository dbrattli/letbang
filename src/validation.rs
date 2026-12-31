//! Validation that accumulates errors across independent `and!` bindings.

/// A validated value, or every error found while validating it.
pub type Validation<T, E> = Result<T, Vec<E>>;

/// An error, or list of errors, that a validation collecting `E` can absorb.
///
/// This is what lets the steps of a `validation!` block be either a
/// `Result<T, E>` or a `Validation<T, E>`.
#[diagnostic::on_unimplemented(
    message = "a validation collecting `{E}` errors cannot absorb `{Self}`",
    label = "expected an error of type `{E}` or `Vec<{E}>`",
    note = "convert the error first, for example with `map_err`"
)]
pub trait IntoErrors<E> {
    /// The errors as a list, which has one item for a single error.
    fn into_errors(self) -> Vec<E>;

    /// Adds the errors to those already collected.
    fn append_to(self, errors: &mut Vec<E>)
    where
        Self: Sized,
    {
        errors.extend(self.into_errors());
    }
}

impl<E> IntoErrors<E> for E {
    fn into_errors(self) -> Vec<E> {
        vec![self]
    }

    fn append_to(self, errors: &mut Vec<E>) {
        errors.push(self);
    }
}

impl<E> IntoErrors<E> for Vec<E> {
    fn into_errors(self) -> Vec<E> {
        self
    }
}

/// Converts a step's outcome, which may have a single error.
pub fn into_validation<T, X, E>(result: Result<T, X>) -> Validation<T, E>
where
    X: IntoErrors<E>,
{
    result.map_err(X::into_errors)
}

/// The value of a step, or `None` after adding its errors to `errors`.
///
/// `errors` comes first so that the compiler knows its type before it checks the
/// step, and then reports a wrong error type at the step.
pub fn collect_errors<T, X, E>(errors: &mut Vec<E>, result: Result<T, X>) -> Option<T>
where
    X: IntoErrors<E>,
{
    match result {
        Ok(value) => Some(value),
        Err(error) => {
            error.append_to(errors);
            None
        }
    }
}

/// Checks every item, collecting the values, or the errors of all that fail.
///
/// `check` can return a `Result<T, E>` or a `Validation<T, E>`. To stop at the
/// first error instead, collect an iterator into a `Result<Vec<T>, E>`.
///
/// ```
/// use letbang::validate_all;
///
/// let parse = |input: &str| input.parse::<u8>().map_err(|_| format!("bad: {input}"));
///
/// assert_eq!(validate_all(["1", "2"], parse), Ok(vec![1, 2]));
/// assert_eq!(
///     validate_all(["1", "x", "y"], parse),
///     Err(vec!["bad: x".to_owned(), "bad: y".to_owned()])
/// );
/// ```
pub fn validate_all<I, T, X, E>(
    items: I,
    mut check: impl FnMut(I::Item) -> Result<T, X>,
) -> Validation<Vec<T>, E>
where
    I: IntoIterator,
    X: IntoErrors<E>,
{
    let mut errors = Vec::new();
    let mut values = Vec::new();
    for item in items {
        values.extend(collect_errors(&mut errors, check(item)));
    }
    if errors.is_empty() {
        Ok(values)
    } else {
        Err(errors)
    }
}
