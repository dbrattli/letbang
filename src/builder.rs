//! The traits that `builder!` lowers to.
//!
//! `builder!` emits method calls, so a builder can implement these traits or
//! provide the same operations as inherent methods with stricter bounds.

/// Runs the examples in the design notes as doctests.
#[cfg(doctest)]
#[doc = include_str!("../docs/design.md")]
struct DesignNotes;

/// A deferred computation that can be invoked once by `run`.
pub type DeferredComputation<'a, C> = Box<dyn FnOnce() -> C + 'a>;

/// A minimal monadic builder interface.
///
/// `Computation<T>` is the builder's representation of a computation producing
/// a `T`. The lifetime parameter allows computations such as `State` to capture
/// borrowed values. Builders are `Copy` so the macro can duplicate them into
/// nested `move` closures. `Delay` and `Run` provide basic deferred execution.
pub trait Builder<'a>: Copy {
    type Computation<T>
    where
        T: 'a;

    type Deferred<T>
    where
        T: 'a;

    /// The error channel handled by `try_with`. Infallible builders use
    /// `std::convert::Infallible`.
    type Error: 'a;

    fn bind<T: 'a, U: 'a, F>(self, computation: Self::Computation<T>, f: F) -> Self::Computation<U>
    where
        F: FnOnce(T) -> Self::Computation<U> + 'a;

    fn return_<T>(self, value: T) -> Self::Computation<T>
    where
        T: 'a;

    fn delay<T: 'a, F>(self, f: F) -> Self::Deferred<T>
    where
        F: FnOnce() -> Self::Computation<T> + 'a;

    fn run<T: 'a>(self, deferred: Self::Deferred<T>) -> Self::Computation<T>;

    /// Runs `f` when `computation` fails, or returns its successful value.
    fn try_with<T: 'a, F>(self, computation: Self::Computation<T>, f: F) -> Self::Computation<T>
    where
        F: FnOnce(Self::Error) -> Self::Computation<T> + 'a;

    fn for_<I, F>(self, iterable: I, f: F) -> Self::Computation<()>
    where
        I: IntoIterator + 'a,
        I::Item: 'a,
        F: FnMut(I::Item) -> Self::Computation<()> + 'a;

    fn while_<C, F>(self, condition: C, f: F) -> Self::Computation<()>
    where
        C: FnMut() -> bool + 'a,
        F: FnMut() -> Self::Computation<()> + 'a;
}

/// A builder that can combine independent computations, enabling `and!`.
///
/// This is separate from `Builder` so that `and!` is a compile error for
/// builders that would otherwise silently run its bindings in sequence.
#[diagnostic::on_unimplemented(
    message = "`{Self}` does not support `and!`",
    label = "this builder cannot merge independent computations",
    note = "use separate `let!` bindings, or a builder implementing `MergeBuilder`"
)]
pub trait MergeBuilder<'a>: Builder<'a> {
    /// Combines two computations, neither of which depends on the other's value.
    fn merge<T: 'a, U: 'a>(
        self,
        left: Self::Computation<T>,
        right: Self::Computation<U>,
    ) -> Self::Computation<(T, U)>;
}
