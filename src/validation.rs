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
