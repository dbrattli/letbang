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
}

impl<E> IntoErrors<E> for E {
    fn into_errors(self) -> Vec<E> {
        vec![self]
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

/// Combines two validations, with the errors of `left` first.
pub fn merge_validations<T, U, E>(
    left: Validation<T, E>,
    right: Validation<U, E>,
) -> Validation<(T, U), E> {
    match (left, right) {
        (Ok(left), Ok(right)) => Ok((left, right)),
        (Err(mut errors), Err(more)) => {
            errors.extend(more);
            Err(errors)
        }
        (Err(errors), Ok(_)) | (Ok(_), Err(errors)) => Err(errors),
    }
}
