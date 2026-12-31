//! `if` with steps in its branches, in both lowering strategies.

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
