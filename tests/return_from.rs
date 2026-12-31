//! `return!` in `builder!` goes through the builder's `return_from`.

use letbang::builder;

/// Counts the computations that blocks finish with.
#[derive(Clone, Copy)]
struct CountingBuilder;

type Counted<T> = (T, u32);

impl CountingBuilder {
    fn return_from<T>(self, (value, count): Counted<T>) -> Counted<T> {
        (value, count + 1)
    }

    fn delay<T, F: FnOnce() -> Counted<T>>(self, body: F) -> F {
        body
    }

    fn run<T>(self, body: impl FnOnce() -> Counted<T>) -> Counted<T> {
        body()
    }
}

#[test]
fn a_builder_can_change_what_return_bang_does() {
    let finish = |done: bool| {
        builder! {
            CountingBuilder;
            if done {
                return! ("early", 0);
            }
            return! ("late", 10);
        }
    };

    assert_eq!(finish(true), ("early", 1));
    assert_eq!(finish(false), ("late", 11));
}
