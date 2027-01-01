//! Errors that know which part of the input they are about.

use std::error::Error;
use std::fmt::{self, Display, Formatter};

use super::{into_validation, IntoErrors, Validation};

/// One step into the input: a field, or an item of a list.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PathSegment {
    /// The name of a field.
    Field(String),
    /// The position of an item, counted from 0.
    Index(usize),
}

impl From<&str> for PathSegment {
    fn from(field: &str) -> Self {
        Self::Field(field.to_owned())
    }
}

impl From<&String> for PathSegment {
    fn from(field: &String) -> Self {
        Self::Field(field.clone())
    }
}

impl From<String> for PathSegment {
    fn from(field: String) -> Self {
        Self::Field(field)
    }
}

impl From<usize> for PathSegment {
    fn from(index: usize) -> Self {
        Self::Index(index)
    }
}

/// Whether a field can be shown as it is, without looking like several segments.
fn is_plain(field: &str) -> bool {
    !field.is_empty() && !field.contains(['.', '[', ']'])
}

/// Where in the input an error is, shown as in `address.lines[2]`.
///
/// A field that is empty or contains `.`, `[`, or `]` is quoted, as in
/// `address["zip.code"]`, so that different paths never look the same.
///
/// An empty path is the input as a whole.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct ErrorPath {
    segments: Vec<PathSegment>,
}

impl ErrorPath {
    /// The segments, from the outermost to the innermost.
    pub fn segments(&self) -> &[PathSegment] {
        &self.segments
    }

    fn prepend(&mut self, segment: PathSegment) {
        self.segments.insert(0, segment);
    }
}

impl Display for ErrorPath {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        for (position, segment) in self.segments.iter().enumerate() {
            match segment {
                PathSegment::Index(index) => write!(formatter, "[{index}]")?,
                PathSegment::Field(field) if !is_plain(field) => write!(formatter, "[{field:?}]")?,
                PathSegment::Field(field) if position == 0 => formatter.write_str(field)?,
                PathSegment::Field(field) => write!(formatter, ".{field}")?,
            }
        }
        Ok(())
    }
}

/// An error and where in the input it is, as made by [`at`].
///
/// It is shown as `path: error`, or only the error if the path is empty.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Located<E> {
    /// Where the error is.
    pub path: ErrorPath,
    /// What is wrong.
    pub error: E,
}

impl<E> Located<E> {
    /// An error about the input as a whole, such as two fields that do not match.
    pub fn whole(error: E) -> Self {
        Self {
            path: ErrorPath::default(),
            error,
        }
    }

    fn within(mut self, segment: PathSegment) -> Self {
        self.path.prepend(segment);
        self
    }
}

impl<E: Display> Display for Located<E> {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> fmt::Result {
        if !self.path.segments.is_empty() {
            write!(formatter, "{}: ", self.path)?;
        }
        self.error.fmt(formatter)
    }
}

impl<E: Error> Error for Located<E> {
    // Not `error` itself, which is already part of the message.
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        self.error.source()
    }
}

/// Records which field or item the errors of a check are about.
///
/// `outcome` can be a `Result<T, E>` or a `Validation<T, E>`. If its errors already
/// have a path, use [`within`] instead. `segment` is only converted after a failure, so
/// naming a field costs nothing when the check succeeds.
///
/// ```
/// use letbang::at;
///
/// let age = at("age", "old".parse::<u8>());
///
/// assert_eq!(age.unwrap_err()[0].to_string(), "age: invalid digit found in string");
/// ```
///
/// If the check returns a `Validation`, the compiler needs to know the type of the
/// result, usually from the signature of the function that returns it:
///
/// ```
/// use letbang::{at, Located, Validation};
///
/// fn password(input: &str) -> Validation<&str, String> {
///     Err(vec![format!("{input} is too short"), format!("{input} has no digit")])
/// }
///
/// let located: Validation<_, Located<String>> = at("password", password("abc"));
///
/// assert_eq!(located.unwrap_err().len(), 2);
/// ```
pub fn at<T, X, E>(
    segment: impl Into<PathSegment>,
    outcome: Result<T, X>,
) -> Validation<T, Located<E>>
where
    X: IntoErrors<E>,
{
    let located: Validation<T, Located<E>> =
        into_validation(outcome).map_err(|errors| errors.into_iter().map(Located::whole).collect());
    within(segment, located)
}

/// Adds a field or item in front of the paths of errors that already have one.
///
/// This is for the parts of a larger input, such as a list or a nested structure.
/// `outcome` can be a `Result<T, Located<E>>` or a `Validation<T, Located<E>>`.
///
/// ```
/// use letbang::{at, validate_all, within};
///
/// let ages = ["36", "old"].into_iter().enumerate();
/// let ages = within("ages", validate_all(ages, |(index, age)| at(index, age.parse::<u8>())));
///
/// assert_eq!(ages.unwrap_err()[0].to_string(), "ages[1]: invalid digit found in string");
/// ```
pub fn within<T, X, E>(
    segment: impl Into<PathSegment>,
    outcome: Result<T, X>,
) -> Validation<T, Located<E>>
where
    X: IntoErrors<Located<E>>,
{
    into_validation(outcome).map_err(|errors| {
        let segment = segment.into();
        let errors = errors.into_iter();
        errors.map(|error| error.within(segment.clone())).collect()
    })
}
