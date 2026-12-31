//! The traits that `builder!` lowers to.
//!
//! `builder!` emits method calls, so a builder can implement these traits or
//! provide the same operations as inherent methods with stricter bounds.

/// Runs the examples in the design notes as doctests.
#[cfg(doctest)]
#[doc = include_str!("../docs/design.md")]
struct DesignNotes;

/// A delayed block, for builders that run their blocks at once.
pub type DeferredComputation<'a, C> = Box<dyn FnOnce() -> C + 'a>;

/// A minimal monadic builder interface.
///
/// `Computation<T>` is the builder's representation of a computation producing
/// a `T`. The lifetime parameter allows lazy computations to capture
/// borrowed values. Builders are `Copy` so the macro can duplicate them into
/// nested `move` closures.
///
/// `delay` and `run` decide when a block starts. A lazy builder makes a delayed
/// block an ordinary computation that starts the block when it is used, and `run`
/// returns it unchanged. An eager one stores the block in a
/// `DeferredComputation`, and `run` calls it.
pub trait Builder<'a>: Copy {
    /// A computation that produces a `T`, such as `Option<T>`. Steps have this type.
    type Computation<T>
    where
        T: 'a;

    /// A block, or the protected body of `try!`, that has not started.
    type Deferred<T>
    where
        T: 'a;

    /// The error channel handled by `try_with`. Infallible builders use
    /// `std::convert::Infallible`.
    type Error: 'a;

    /// Runs `computation`, and then `f` with its value, for `let!`, `do!`, and `match!`.
    ///
    /// Also joins a loop, `if`, or `match` to the rest of the block.
    fn bind<T: 'a, U: 'a, F>(self, computation: Self::Computation<T>, f: F) -> Self::Computation<U>
    where
        F: FnOnce(T) -> Self::Computation<U> + 'a;

    /// A computation that only produces `value`, for `return`.
    fn return_<T>(self, value: T) -> Self::Computation<T>
    where
        T: 'a;

    /// Finishes with the result of `computation`, for `return!`.
    fn return_from<T: 'a>(self, computation: Self::Computation<T>) -> Self::Computation<T> {
        computation
    }

    /// Wraps a block, or the protected body of `try!`, without starting it.
    fn delay<T: 'a, F>(self, f: F) -> Self::Deferred<T>
    where
        F: FnOnce() -> Self::Computation<T> + 'a;

    /// Turns the delayed block into the value of the whole `builder!` block.
    fn run<T: 'a>(self, deferred: Self::Deferred<T>) -> Self::Computation<T>;

    /// Runs `body`, and then `f` if it fails.
    fn try_with<T: 'a, F>(self, body: Self::Deferred<T>, f: F) -> Self::Computation<T>
    where
        F: FnOnce(Self::Error) -> Self::Computation<T> + 'a;

    /// Runs `f` for each item in turn, for `for!`.
    fn for_<I, F>(self, iterable: I, f: F) -> Self::Computation<()>
    where
        I: IntoIterator + 'a,
        I::Item: 'a,
        F: FnMut(I::Item) -> Self::Computation<()> + 'a;

    /// Runs `f` for as long as `condition` is true, for `while!`.
    fn while_<C, F>(self, condition: C, f: F) -> Self::Computation<()>
    where
        C: FnMut() -> bool + 'a,
        F: FnMut() -> Self::Computation<()> + 'a;
}

/// A builder that can combine independent computations, enabling `and!`.
///
/// This is separate from `Builder` so that `and!` is a compile error for
/// builders that would otherwise silently run its bindings in sequence:
///
/// ```compile_fail
/// let sum = letbang::builder! {
///     letbang::OptionBuilder;
///     let! a = Some(1);
///     and! b = Some(2);
///     return a + b;
/// };
/// ```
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
