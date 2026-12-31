//! `if` and `match` with steps in their branches, in both lowering strategies.

use std::cell::RefCell;
use std::future::ready;

use futures::executor::block_on;
use letbang::{async_result, builder, option, result, validation, ResultBuilder};

fn positive(value: i32) -> Result<i32, String> {
    if value > 0 {
        Ok(value)
    } else {
        Err(format!("{value} is not positive"))
    }
}

#[test]
fn direct_blocks_run_the_chosen_branch() {
    let classify = |value: i32| {
        result! {
            if value == 0 {
                return "zero";
            } else if value > 100 {
                do! positive(-value);
            } else {
                let checked = value;
                do! positive(checked);
            }
            return "small";
        }
    };

    assert_eq!(classify(0), Ok("zero"));
    assert_eq!(classify(1), Ok("small"));
    assert_eq!(classify(-1), Err("-1 is not positive".to_owned()));
    assert_eq!(classify(101), Err("-101 is not positive".to_owned()));
}

#[test]
fn builder_blocks_run_the_chosen_branch() {
    let classify = |value: i32| {
        builder! {
            ResultBuilder::<String>::new();
            if value == 0 {
                return "zero";
            } else if value > 100 {
                do! positive(-value);
            } else {
                let checked = value;
                do! positive(checked);
            }
            return "small";
        }
    };

    assert_eq!(classify(0), Ok("zero"));
    assert_eq!(classify(1), Ok("small"));
    assert_eq!(classify(-1), Err("-1 is not positive".to_owned()));
    assert_eq!(classify(101), Err("-101 is not positive".to_owned()));
}

#[test]
fn a_block_can_end_in_an_if() {
    let direct = |name: Option<&str>| {
        option! {
            if let Some(name) = name {
                let! first = name.chars().next();
                return first;
            } else {
                return '?';
            }
        }
    };
    let built = |name: Option<&'static str>| {
        builder! {
            ResultBuilder::<String>::new();
            if let Some(name) = name {
                let! length = positive(name.len() as i32);
                return length;
            } else {
                return! positive(0);
            }
        }
    };

    assert_eq!(direct(Some("ada")), Some('a'));
    assert_eq!(direct(Some("")), None);
    assert_eq!(direct(None), Some('?'));
    assert_eq!(built(Some("ada")), Ok(3));
    assert_eq!(built(None), Err("0 is not positive".to_owned()));
}

#[test]
fn guards_can_use_values_that_the_rest_takes() {
    let greet = |name: String| {
        builder! {
            ResultBuilder::<String>::new();
            if name.is_empty() {
                return "hello".to_owned();
            }
            let! _length = positive(1);
            return name;
        }
    };

    assert_eq!(greet(String::new()), Ok("hello".to_owned()));
    assert_eq!(greet("ada".to_owned()), Ok("ada".to_owned()));
}

#[test]
fn bindings_in_a_branch_do_not_reach_the_rest() {
    let direct = |early: bool| {
        result! {
            let value = 1;
            if early {
                return 0;
            } else {
                let! value = positive(2);
                do! positive(value);
            }
            return value;
        }
    };
    let built = |early: bool| {
        builder! {
            ResultBuilder::<String>::new();
            let value = 1;
            if early {
                return 0;
            } else {
                let! value = positive(2);
                do! positive(value);
            }
            return value;
        }
    };

    assert_eq!((direct(false), direct(true)), (Ok(1), Ok(0)));
    assert_eq!((built(false), built(true)), (Ok(1), Ok(0)));
}

#[test]
fn loops_can_contain_branches() {
    let visited = RefCell::new(Vec::new());
    let visited = &visited;
    let built = builder! {
        ResultBuilder::<String>::new();
        for! value in [1, -2, 3] {
            if value > 0 {
                do! positive(value);
                let _ = visited.borrow_mut().push(value);
            }
        }
        return visited.borrow().len();
    };

    assert_eq!(built, Ok(2));
    assert_eq!(*visited.borrow(), [1, 3]);
}

#[test]
fn direct_branches_can_return_partially_and_end_in_try() {
    let recover = |value: i32| {
        result! {
            if value < 10 {
                if value == 5 {
                    return 50;
                }
                do! positive(value);
            } else {
                try! {
                    let! checked = positive(10 - value);
                    return checked;
                } with error => {
                    return error.len() as i32;
                }
            }
            return value;
        }
    };

    assert_eq!(recover(5), Ok(50));
    assert_eq!(recover(6), Ok(6));
    assert_eq!(recover(-1), Err("-1 is not positive".to_owned()));
    assert_eq!(recover(11), Ok("-1 is not positive".len() as i32));
}

#[test]
fn every_direct_macro_supports_branches() {
    let validated = |strict: bool| {
        validation! {
            if strict {
                let! _a = positive(0);
                and! _b = positive(-1);
            }
            return 1;
        }
    };
    assert_eq!(validated(false), Ok(1));
    assert_eq!(validated(true).unwrap_err().len(), 2);

    let computation = |cached: Option<i32>| {
        async_result! {
            if let Some(value) = cached {
                return value;
            }
            let! value = ready(positive(2));
            return value;
        }
    };
    assert_eq!(block_on(computation(Some(1))), Ok(1));
    assert_eq!(block_on(computation(None)), Ok(2));
}

#[derive(Clone, Copy)]
enum Shape {
    Point,
    Square(i32),
    Rectangle { width: i32, height: i32 },
}

#[test]
fn a_block_can_end_in_a_match() {
    let direct = |shape: Shape| {
        result! {
            match shape {
                Shape::Point => { return 0; }
                Shape::Square(side) | Shape::Rectangle { width: side, height: 1 } => {
                    let! side = positive(side);
                    return side * side;
                }
                Shape::Rectangle { width, height } if width == height => {
                    return! positive(-1);
                },
                Shape::Rectangle { width, height } => {
                    let! width = positive(width);
                    let! height = positive(height);
                    return width * height;
                }
            }
        }
    };
    let built = |shape: Shape| {
        builder! {
            ResultBuilder::<String>::new();
            match shape {
                Shape::Point => { return 0; }
                Shape::Square(side) | Shape::Rectangle { width: side, height: 1 } => {
                    let! side = positive(side);
                    return side * side;
                }
                Shape::Rectangle { width, height } if width == height => {
                    return! positive(-1);
                },
                Shape::Rectangle { width, height } => {
                    let! width = positive(width);
                    let! height = positive(height);
                    return width * height;
                }
            }
        }
    };
    let rectangle = |width, height| Shape::Rectangle { width, height };

    for (shape, expected) in [
        (Shape::Point, Ok(0)),
        (Shape::Square(3), Ok(9)),
        (Shape::Square(-3), Err("-3 is not positive".to_owned())),
        (rectangle(4, 1), Ok(16)),
        (rectangle(2, 2), Err("-1 is not positive".to_owned())),
        (rectangle(2, 3), Ok(6)),
    ] {
        assert_eq!(direct(shape), expected);
        assert_eq!(built(shape), expected);
    }
}

#[test]
fn the_rest_follows_the_arms_that_do_not_return() {
    let direct = |value: Option<i32>| {
        result! {
            let total = 1;
            match value {
                None => { return 0; }
                Some(0) => {}
                Some(value) => {
                    let! total = positive(value);
                    do! positive(total);
                }
            }
            return total;
        }
    };
    let built = |value: Option<i32>| {
        builder! {
            ResultBuilder::<String>::new();
            let total = 1;
            match value {
                None => { return 0; }
                Some(0) => {}
                Some(value) => {
                    let! total = positive(value);
                    do! positive(total);
                }
            }
            return total;
        }
    };

    for (value, expected) in [
        (None, Ok(0)),
        (Some(0), Ok(1)),
        (Some(5), Ok(1)),
        (Some(-5), Err("-5 is not positive".to_owned())),
    ] {
        assert_eq!(direct(value), expected);
        assert_eq!(built(value), expected);
    }
}

#[test]
fn loops_can_contain_a_match() {
    let built = builder! {
        ResultBuilder::<String>::new();
        for! value in [Some(1), None, Some(-1), Some(2)] {
            match value {
                Some(value) => { do! positive(value); }
                None => {}
            }
        }
        return ();
    };

    assert_eq!(built, Err("-1 is not positive".to_owned()));
}

#[test]
fn async_and_validation_blocks_support_match() {
    let computation = |source: Result<i32, &'static str>| {
        async_result! {
            match source {
                Ok(value) => { return! ready(positive(value)); }
                Err(name) => {
                    let! length = ready(positive(name.len() as i32));
                    return length;
                }
            }
        }
    };
    assert_eq!(block_on(computation(Ok(4))), Ok(4));
    assert_eq!(block_on(computation(Err("ada"))), Ok(3));

    let validated = validation! {
        match Some((0, -1)) {
            Some((a, b)) => {
                let! _a = positive(a);
                and! _b = positive(b);
            }
            None => {}
        }
        return ();
    };
    assert_eq!(validated.unwrap_err().len(), 2);
}
