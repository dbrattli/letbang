//! Writing a builder: lazy sequences with `yield`, using inherent methods.
//!
//! For sequences in your own code, use `letbang::seq!` instead, whose blocks can
//! borrow their own values. This shows how a builder supports `yield`.
//!
//! The `Builder` trait does not fit sequences, because its loops do not produce
//! items. `builder!` only needs the methods for the forms that a block uses, so
//! this builder simply defines those.
//!
//! Every part of a sequence is a boxed iterator, so this is slower than a plain
//! iterator chain. Avoid recursion with `yield!` at the end to produce a long
//! sequence: each item passes through every level above it, so the time grows with
//! the square of the length. Use a loop instead.
//!
//! Run it with `cargo run --example seq_builder`.

use std::iter;

use letbang::builder;

/// Like `seq { ... }` in F#. A small macro gives a builder a syntax of its own.
macro_rules! seq {
    ($($body:tt)*) => { builder! { SeqBuilder; $($body)* } };
}

struct Node {
    left: Tree,
    value: &'static str,
    right: Tree,
}

type Tree = Option<Box<Node>>;

fn tree(left: Tree, value: &'static str, right: Tree) -> Tree {
    Some(Box::new(Node { left, value, right }))
}

fn sample_tree() -> Tree {
    let right = tree(tree(None, "c", None), "d", None);
    tree(tree(None, "a", None), "b", right)
}

/// Visits a tree in order, going only as far as the consumer asks.
fn in_order(tree: &Tree) -> Seq<'_, &'static str> {
    seq! {
        for! node in tree {
            yield! in_order(&node.left);
            yield node.value;
            yield! in_order(&node.right);
        }
    }
}

fn main() {
    println!("{:?}", in_order(&sample_tree()).collect::<Vec<_>>());

    let start = seq! {
        for! step in ["ready", "steady"] {
            yield format!("{step}...");
        }
        yield "go!".to_owned();
    };
    println!("{}", start.collect::<Vec<_>>().join(" "));
}

/// A lazy sequence of items.
struct Seq<'a, T>(Box<dyn Iterator<Item = T> + 'a>);

impl<'a, T> Seq<'a, T> {
    fn new(items: impl Iterator<Item = T> + 'a) -> Self {
        Self(Box::new(items))
    }
}

impl<T> Iterator for Seq<'_, T> {
    type Item = T;

    fn next(&mut self) -> Option<T> {
        self.0.next()
    }
}

/// A builder for `Seq` computations.
#[derive(Clone, Copy)]
struct SeqBuilder;

// `main` does not use every form, but the tests do.
#[allow(dead_code)]
impl SeqBuilder {
    /// `yield value;`
    fn yield_<'a, T: 'a>(self, value: T) -> Seq<'a, T> {
        Seq::new(iter::once(value))
    }

    /// `yield! items;`
    fn yield_from<'a, T: 'a, I>(self, items: I) -> Seq<'a, T>
    where
        I: IntoIterator<Item = T>,
        I::IntoIter: 'a,
    {
        Seq::new(items.into_iter())
    }

    /// The end of a block that does not end in a `yield` or a loop.
    fn zero<'a, T: 'a>(self) -> Seq<'a, T> {
        Seq::new(iter::empty())
    }

    /// Two parts of a block. The second is delayed, so it starts once the consumer
    /// has taken everything from the first.
    fn combine<'a, T: 'a>(self, first: Seq<'a, T>, second: Seq<'a, T>) -> Seq<'a, T> {
        Seq::new(first.chain(second))
    }

    /// A sequence that starts `body` when its first item is requested.
    fn delay<'a, T: 'a>(self, body: impl FnOnce() -> Seq<'a, T> + 'a) -> Seq<'a, T> {
        Seq::new(iter::once_with(body).flatten())
    }

    fn run<'a, T>(self, delayed: Seq<'a, T>) -> Seq<'a, T> {
        delayed
    }

    fn for_<'a, T: 'a, I>(
        self,
        items: I,
        body: impl FnMut(I::Item) -> Seq<'a, T> + 'a,
    ) -> Seq<'a, T>
    where
        I: IntoIterator,
        I::IntoIter: 'a,
    {
        Seq::new(items.into_iter().flat_map(body))
    }

    fn while_<'a, T: 'a>(
        self,
        mut condition: impl FnMut() -> bool + 'a,
        mut body: impl FnMut() -> Seq<'a, T> + 'a,
    ) -> Seq<'a, T> {
        Seq::new(iter::from_fn(move || condition().then(&mut body)).flatten())
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;

    #[test]
    fn yields_run_in_order() {
        let items = seq! {
            yield 1;
            let two = 2;
            yield two;
            yield! [3, 4];
            for! n in 5..7 {
                yield n;
                yield n * 10;
            }
            let _done = true;
        };

        assert_eq!(items.collect::<Vec<_>>(), [1, 2, 3, 4, 5, 50, 6, 60]);
    }

    #[test]
    fn branches_can_yield() {
        let items = seq! {
            for! n in 1..=6 {
                if n % 3 == 0 {
                    yield "fizz".to_owned();
                } else if n == 5 {
                    yield "buzz".to_owned();
                    yield "!".to_owned();
                } else if n > 1 {
                    yield n.to_string();
                }
            }
            if false {
                yield "never".to_owned();
            }
            yield "done".to_owned();
        };

        assert_eq!(
            items.collect::<Vec<_>>(),
            ["2", "fizz", "4", "buzz", "!", "fizz", "done"]
        );
    }

    #[test]
    fn plain_statements_run_when_the_consumer_reaches_them() {
        let log = &RefCell::new(Vec::new());
        let mut items = seq! {
            log.borrow_mut().push("start");
            yield 1;
            log.borrow_mut().push("end");
        };

        assert!(log.borrow().is_empty());
        assert_eq!(items.next(), Some(1));
        assert_eq!(*log.borrow(), ["start"]);
        assert_eq!(items.next(), None);
        assert_eq!(*log.borrow(), ["start", "end"]);
    }

    #[test]
    fn match_arms_can_yield() {
        let items = seq! {
            for! step in [Some("a"), None, Some("b")] {
                match step {
                    Some(step) => {
                        yield step;
                        yield "then";
                    }
                    None => {}
                }
            }
            yield "done";
        };

        assert_eq!(
            items.collect::<Vec<_>>(),
            ["a", "then", "b", "then", "done"]
        );
    }

    #[test]
    fn code_runs_only_when_an_item_is_requested() {
        let log = RefCell::new(Vec::new());
        let log = &log;
        let mut items = seq! {
            let _ = log.borrow_mut().push("start");
            yield 1;
            let _ = log.borrow_mut().push("middle");
            yield 2;
            let _ = log.borrow_mut().push("end");
        };

        assert!(log.borrow().is_empty());
        assert_eq!(items.next(), Some(1));
        assert_eq!(*log.borrow(), ["start"]);
        assert_eq!(items.next(), Some(2));
        assert_eq!(*log.borrow(), ["start", "middle"]);
        assert_eq!(items.next(), None);
        assert_eq!(*log.borrow(), ["start", "middle", "end"]);
    }

    #[test]
    fn infinite_sequences_can_be_consumed_in_part() {
        fn powers<'a>(value: u32) -> Seq<'a, u32> {
            seq! {
                yield value;
                yield! powers(value * 2);
            }
        }
        assert_eq!(powers(1).take(5).collect::<Vec<_>>(), [1, 2, 4, 8, 16]);

        let pairs = seq! {
            for! a in 1.. {
                for! b in 1..a {
                    yield (a, b);
                }
            }
        };
        assert_eq!(pairs.take(3).collect::<Vec<_>>(), [(2, 1), (3, 1), (3, 2)]);
    }

    #[test]
    fn while_checks_its_condition_between_items() {
        let remaining = Cell::new(3);
        let remaining = &remaining;
        let items = seq! {
            while! remaining.get() > 0 {
                yield remaining.get();
                let _ = remaining.set(remaining.get() - 1);
            }
            yield 0;
        };

        assert_eq!(items.collect::<Vec<_>>(), [3, 2, 1, 0]);
    }

    #[test]
    fn a_traversal_visits_the_tree_in_order() {
        assert_eq!(
            in_order(&sample_tree()).collect::<Vec<_>>(),
            ["a", "b", "c", "d"]
        );
    }
}
