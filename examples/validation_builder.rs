//! Writing a builder: steps joined by `and!`, by implementing `MergeBuilder`.
//!
//! The other operations are the same as for a `Result`, so they are delegated to
//! `ResultBuilder`. In your own code, use the `validation!` macro instead: it has
//! fewer limitations.
//!
//! Run it with `cargo run --example validation_builder`.

use std::marker::PhantomData;

use letbang::{builder, Builder, DeferredComputation, MergeBuilder, ResultBuilder};

/// A validated value, or every error found while validating it.
type Validation<T, E> = Result<T, Vec<E>>;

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

fn person(raw_name: &str, raw_age: Option<&str>) -> Validation<(String, u8), &'static str> {
    builder! {
        ValidationBuilder::new();
        let! raw_age = raw_age.ok_or_else(|| vec!["age is missing"]);
        let! name = name(raw_name);
        and! age = age(raw_age);
        return (name, age);
    }
}

fn main() {
    println!("{:?}", person("Ada", Some("36")));
    println!("{:?}", person("", Some("old")));
    println!("{:?}", person("", None));
}

/// A builder for `Validation<T, E>` computations.
///
/// Bindings joined by `and!` are all checked and their errors are collected in
/// source order. A later `let!` may depend on earlier values, so it only runs
/// once everything before it has succeeded.
pub struct ValidationBuilder<E> {
    marker: PhantomData<fn() -> E>,
}

impl<E> ValidationBuilder<E> {
    pub fn new() -> Self {
        Self {
            marker: PhantomData,
        }
    }

    /// Everything except `merge` behaves like a `Result` with a `Vec` of errors.
    fn sequential(self) -> ResultBuilder<Vec<E>> {
        ResultBuilder::new()
    }
}

impl<E> Copy for ValidationBuilder<E> {}

impl<E> Clone for ValidationBuilder<E> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<E> Default for ValidationBuilder<E> {
    fn default() -> Self {
        Self::new()
    }
}

impl<'a, E: 'a> Builder<'a> for ValidationBuilder<E> {
    type Computation<T: 'a> = Validation<T, E>;
    type Deferred<T: 'a> = DeferredComputation<'a, Validation<T, E>>;
    type Error = Vec<E>;

    fn bind<T: 'a, U: 'a, F>(self, computation: Self::Computation<T>, f: F) -> Self::Computation<U>
    where
        F: FnOnce(T) -> Self::Computation<U> + 'a,
    {
        self.sequential().bind(computation, f)
    }

    fn return_<T>(self, value: T) -> Self::Computation<T>
    where
        T: 'a,
    {
        self.sequential().return_(value)
    }

    fn delay<T: 'a, F>(self, f: F) -> Self::Deferred<T>
    where
        F: FnOnce() -> Self::Computation<T> + 'a,
    {
        self.sequential().delay(f)
    }

    fn run<T: 'a>(self, deferred: Self::Deferred<T>) -> Self::Computation<T> {
        self.sequential().run(deferred)
    }

    fn try_with<T: 'a, F>(self, computation: Self::Computation<T>, f: F) -> Self::Computation<T>
    where
        F: FnOnce(Vec<E>) -> Self::Computation<T> + 'a,
    {
        self.sequential().try_with(computation, f)
    }

    fn for_<I, F>(self, iterable: I, f: F) -> Self::Computation<()>
    where
        I: IntoIterator + 'a,
        I::Item: 'a,
        F: FnMut(I::Item) -> Self::Computation<()> + 'a,
    {
        self.sequential().for_(iterable, f)
    }

    fn while_<C, F>(self, condition: C, f: F) -> Self::Computation<()>
    where
        C: FnMut() -> bool + 'a,
        F: FnMut() -> Self::Computation<()> + 'a,
    {
        self.sequential().while_(condition, f)
    }
}

impl<'a, E: 'a> MergeBuilder<'a> for ValidationBuilder<E> {
    fn merge<T: 'a, U: 'a>(
        self,
        left: Self::Computation<T>,
        right: Self::Computation<U>,
    ) -> Self::Computation<(T, U)> {
        match (left, right) {
            (Ok(left), Ok(right)) => Ok((left, right)),
            (Err(mut errors), Err(more)) => {
                errors.extend(more);
                Err(errors)
            }
            (Err(errors), Ok(_)) | (Ok(_), Err(errors)) => Err(errors),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn and_collects_errors_in_source_order() {
        assert_eq!(person("Ada", Some("36")), Ok(("Ada".to_owned(), 36)));
        assert_eq!(
            person("", Some("old")),
            Err(vec!["name is empty", "age is not a number"])
        );
    }

    #[test]
    fn a_group_only_runs_after_earlier_steps_succeed() {
        assert_eq!(person("", None), Err(vec!["age is missing"]));
    }

    #[test]
    fn and_supports_patterns_annotations_and_loops() {
        let value = builder! {
            ValidationBuilder::<&str>::new();
            for! raw_age in ["1", "2"] {
                let! _name = name("Ada");
                and! _age = age(raw_age);
            }
            let! (a, b) = Ok((1, 2));
            and! [c, d]: [u8; 2] = Ok([3, 4]);
            and! e = age("5");
            return a + b + c + d + e;
        };

        assert_eq!(value, Ok(15));
    }

    #[test]
    fn blocks_can_be_generic_over_merge_builders() {
        fn pair<'a, B: MergeBuilder<'a> + 'a>(
            builder: B,
            [first, second]: [B::Computation<u8>; 2],
        ) -> B::Computation<(u8, u8)> {
            builder! {
                builder;
                let! first = first;
                and! second = second;
                return (first, second);
            }
        }

        assert_eq!(
            pair(ValidationBuilder::new(), [Err(vec!["a"]), Err(vec!["b"])]),
            Err(vec!["a", "b"])
        );
    }
}
