use std::cell::{Cell, RefCell};
use std::sync::Mutex;
use std::thread;

use letbang::seq;

type Items<'a, T> = Box<dyn Iterator<Item = T> + 'a>;

struct SetOnDrop<'a>(&'a Cell<bool>);

impl Drop for SetOnDrop<'_> {
    fn drop(&mut self) {
        self.0.set(true);
    }
}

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
fn branches_and_arms_can_yield() {
    let items = seq! {
        for! n in 1..=5 {
            if n % 3 == 0 {
                yield "fizz".to_owned();
            } else if n == 5 {
                yield "buzz".to_owned();
                yield "!".to_owned();
            } else if n > 1 {
                yield n.to_string();
            }
        }
        match Some(2) {
            Some(n) if n > 5 => {}
            Some(n) => { yield format!("some {n}"); }
            None => { yield! None; }
        }
    };

    assert_eq!(
        items.collect::<Vec<_>>(),
        ["2", "fizz", "4", "buzz", "!", "some 2"]
    );
}

#[test]
fn code_runs_only_when_an_item_is_requested() {
    let log = RefCell::new(Vec::new());
    let log = &log;
    let mut items = seq! {
        log.borrow_mut().push("start");
        yield 1;
        log.borrow_mut().push("middle");
        yield 2;
        log.borrow_mut().push("end");
    };

    assert!(log.borrow().is_empty());
    assert_eq!(items.next(), Some(1));
    assert_eq!(*log.borrow(), ["start"]);
    assert_eq!(items.next(), Some(2));
    assert_eq!(*log.borrow(), ["start", "middle"]);
    assert_eq!(items.next(), None);
    assert_eq!(*log.borrow(), ["start", "middle", "end"]);
    assert_eq!(items.next(), None);
}

#[test]
fn an_infinite_sequence_can_be_consumed_in_part() {
    let powers = seq! {
        let mut value = 1_u32;
        while! true {
            yield value;
            value *= 2;
        }
    };
    let pairs = seq! {
        for! a in 1.. {
            for! b in 1..a {
                yield (a, b);
            }
        }
    };

    assert_eq!(powers.take(5).collect::<Vec<_>>(), [1, 2, 4, 8, 16]);
    assert_eq!(pairs.take(3).collect::<Vec<_>>(), [(2, 1), (3, 1), (3, 2)]);
}

#[test]
fn a_block_can_borrow_its_own_values() {
    fn words(text: &str) -> impl Iterator<Item = String> + '_ {
        seq! {
            let upper = text.to_uppercase();
            for! word in upper.split(' ') {
                yield word.to_owned();
            }
            yield format!("{} letters", upper.len());
        }
    }

    assert_eq!(
        words("so it goes").collect::<Vec<_>>(),
        ["SO", "IT", "GOES", "10 letters"]
    );
}

#[test]
fn sequences_can_be_recursive() {
    struct Node {
        left: Option<Box<Node>>,
        value: i32,
        right: Option<Box<Node>>,
    }
    fn node(left: Option<Node>, value: i32, right: Option<Node>) -> Node {
        let (left, right) = (left.map(Box::new), right.map(Box::new));
        Node { left, value, right }
    }
    fn in_order(tree: Option<&Node>) -> Items<'_, i32> {
        Box::new(seq! {
            if let Some(node) = tree {
                yield! in_order(node.left.as_deref());
                yield node.value;
                yield! in_order(node.right.as_deref());
            }
        })
    }

    let right = node(Some(node(None, 3, None)), 4, None);
    let tree = node(Some(node(None, 1, None)), 2, Some(right));

    assert_eq!(in_order(Some(&tree)).collect::<Vec<_>>(), [1, 2, 3, 4]);
}

#[test]
fn a_sequence_drops_what_it_holds_when_it_ends_or_is_dropped() {
    let dropped = Cell::new(false);
    let dropped = &dropped;
    let items = || {
        dropped.set(false);
        seq! {
            let _guard = SetOnDrop(dropped);
            yield 1;
        }
    };

    let mut finished = items();
    assert_eq!(finished.next(), Some(1));
    assert!(!dropped.get());
    assert_eq!(finished.next(), None);
    assert!(dropped.get());

    let mut abandoned = items();
    assert_eq!(abandoned.next(), Some(1));
    assert!(!dropped.get());
    drop(abandoned);
    assert!(dropped.get());
}

#[test]
fn a_yield_drops_its_temporaries_before_pausing() {
    let total = Mutex::new(1);
    let total = &total;
    let mut items = seq! {
        yield *total.lock().unwrap();
        yield *total.lock().unwrap();
    };

    assert_eq!(items.next(), Some(1));
    *total.try_lock().expect("the lock is still held") = 2;
    assert_eq!(items.next(), Some(2));
}

#[test]
fn a_sequence_is_send_when_its_contents_are() {
    let names = vec!["a".to_owned(), "b".to_owned()];
    let mut items = seq! {
        for! name in &names {
            yield name.clone();
        }
        yield names.concat();
    };

    assert_eq!(items.next().as_deref(), Some("a"));
    let rest = thread::spawn(move || items.collect::<Vec<_>>());
    assert_eq!(rest.join().unwrap(), ["b", "ab"]);
}

#[test]
fn a_sequence_can_be_empty() {
    let empty: Vec<i32> = seq! {}.collect();
    let skipped: Vec<i32> = seq! {
        if false {
            yield 1;
        }
    }
    .collect();

    assert!(empty.is_empty());
    assert!(skipped.is_empty());
}
