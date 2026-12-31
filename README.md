# letbang: computation expressions for Rust

`letbang` brings the idea behind F# computation expressions to Rust. You write
steps in order with `let!`, and a *builder* decides what happens between them:
collect every error, run steps concurrently, thread state, or parse input.

It is most useful where `?` falls short. `?` stops at the first error, but a
form should report all of them:

```rust
use letbang::{builder, ValidationBuilder};

fn name(input: &str) -> Result<String, &'static str> {
    if input.is_empty() {
        Err("name is empty")
    } else {
        Ok(input.to_owned())
    }
}

fn age(input: &str) -> Result<u8, &'static str> {
    input.parse().map_err(|_| "age is not a number")
}

let person = builder! {
    ValidationBuilder::new();
    let! name = name("");
    and! age = age("old");
    return (name, age);
};

assert_eq!(person, Err(vec!["name is empty", "age is not a number"]));
```

`letbang` is experimental, and its API may change between releases. It borrows
ideas from F#, but does not accept F# source code.

## Install

```sh
cargo add letbang
```

## Builders

A `builder!` block starts with a builder, followed by the steps:

| Builder | Each step is a | Behavior | `and!` |
|---|---|---|---|
| `ValidationBuilder` | `Result<T, E>` or `Validation<T, E>` | Collects errors | Checks every step |
| `AsyncResultBuilder` | `AsyncResult<T, E>` | See [Async](#async) | Runs steps concurrently |
| `SendAsyncResultBuilder` | `SendAsyncResult<T, E>` | Same, for multi-threaded executors | Runs steps concurrently |
| `StateBuilder` | `State<S, T>` | Threads state through the steps | No |
| `ParserBuilder` | `Parser<T>` | Threads the remaining input | No |
| `ResultBuilder` | `Result<T, E>` | Stops at the first `Err` | No |
| `OptionBuilder` | `Option<T>` | Stops at the first `None` | No |

Three macros take no builder: `result!`, `option!`, and [`async_result!`](#async).
They expand to ordinary statements, without closures, so they have fewer
[limitations](#limitations) and are the better choice where they apply. You can also [write your own builder][own-builder].

### Validation

Steps joined by `and!` are all checked, and their errors are collected in source
order. They cannot use each other's values. A later `let!` can use all of them,
and only runs if they all succeeded.

The block produces a `Validation<T, E>`, an alias for `Result<T, Vec<E>>`. Steps
can return that or a plain `Result<T, E>`, so ordinary functions work unchanged
and validations can be nested.

Because both forms are accepted, the compiler sometimes needs help:

- If every step returns a `Validation`, name the error type:
  `ValidationBuilder::<&str>::new()`.
- A literal `Ok(1)` as a step needs `Ok::<_, &str>(1)`.

### Async

`async_result!` runs asynchronous steps in order, or concurrently with `and!`.
Steps are ordinary futures of a `Result`, so any `async fn` will do, and they can
borrow values from earlier steps. It works with any executor:

```rust
use futures::executor::block_on;
use letbang::async_result;

struct Shop {
    discount: u32,
}

async fn open(name: &str) -> Result<Shop, String> {
    if name.is_empty() {
        Err("shop has no name".to_owned())
    } else {
        Ok(Shop { discount: 1 })
    }
}

async fn price(shop: &Shop, item: &str) -> Result<u32, String> {
    match item {
        "tea" => Ok(5 - shop.discount),
        "cake" => Ok(8 - shop.discount),
        _ => Err(format!("no {item} here")),
    }
}

let total = async_result! {
    let! shop = open("corner");
    let! tea = price(&shop, "tea");
    and! cake = price(&shop, "cake");
    return tea + cake;
};

assert_eq!(block_on(total), Ok(11));
```

Here the two prices are fetched concurrently, once the shop is open. The first
failure is returned at once, and unfinished steps are dropped, which cancels them
at their current `.await`. If several steps fail in the same poll, the first in
source order wins. All steps share one task, so they are concurrent but not
parallel.

Nothing runs until the future is awaited. Like `async move`, the block takes
ownership of the variables it uses. Its future is `Send` when everything it holds
across an `.await` is, so it works with `tokio::spawn`.

`AsyncResultBuilder` and `SendAsyncResultBuilder` do the same through `builder!`,
but need boxed futures, and their steps cannot borrow from earlier ones. Prefer
`async_result!`.

### State

Each step takes the current state and returns `(value, new_state)`:

```rust
use letbang::{builder, State, StateBuilder};

let computation = builder! {
    StateBuilder::<i32>::new();
    let! a = State::new(|state: i32| (state + 1, state + 1));
    let! b = State::new(|state: i32| (state * 2, state * 2));
    return a + b;
};

assert_eq!(computation.run(3), (12, 8));
```

### Parsers

Each step takes the input and returns `(value, remaining_input)`:

```rust
use letbang::{builder, ParseError, Parser, ParserBuilder};

fn token<'a>(expected: &'static str) -> Parser<'a, &'static str> {
    Parser::new(move |input: &'a str| match input.strip_prefix(expected) {
        Some(remaining) => Ok((expected, remaining)),
        None => Err(ParseError::new(format!("expected {expected}"))),
    })
}

let parser = builder! {
    ParserBuilder::new();
    let! first = token("a");
    let! second = token("b");
    return (first, second);
};

assert_eq!(parser.parse("ab!"), Ok((("a", "b"), "!")));
```

`State` and `Parser` values are lazy and can be run only once.

## Syntax

| Form | Meaning |
|---|---|
| `let pattern = value;` | Bind an ordinary value |
| `let! pattern = step;` | Run a step and bind its value |
| `and! pattern = step;` | Bind an independent step; must follow a `let!` or `and!` |
| `do! step;` | Run a step and ignore its value |
| `for! pattern in items { ... }` | Repeat the body for each item |
| `while! condition { ... }` | Repeat the body while a `bool` expression is true |
| `return value;` | Finish with a value |
| `return! step;` | Finish with a step's own result |
| `try! { ... } with pattern => { ... }` | Finish with a block, or a handler if it fails |

A block ends with `return`, `return!`, or `try!`, and so do both parts of a
`try!`. Loop bodies can contain `let`, `let!`, `and!`, `do!`, and other loops.
Bindings can have a type, as in `let! x: i32 = step;`.

```rust
use letbang::result;

fn half(x: i32) -> Result<i32, &'static str> {
    if x % 2 == 0 {
        Ok(x / 2)
    } else {
        Err("odd number")
    }
}

let recovered = result! {
    for! x in [2, 4] {
        do! half(x);
    }
    try! {
        let! value = half(3);
        return value;
    } with error => {
        return if error == "odd number" { 7 } else { 8 };
    }
};

assert_eq!(recovered, Ok(7));
```

## Limitations

- **Bindings:** patterns must be irrefutable, and there is no `let ... else`.
- **Statements:** a block contains only the forms above. Put other statements in
  the braces of an ordinary expression, such as `let _ = { ... };`.
- **Control flow:** `?`, `return`, `break`, `continue`, and `.await` cannot leave
  an expression inside a block, and are compile errors. Use `let!` in place of
  `?`. They still work within a closure, `async` block, or ordinary loop. The
  check cannot see into the arguments of other macros, such as `vec![x?]`.
- **Loops:** `for!` and `while!` have no `break`, `continue`, or early `return`.
- **Captures:** `builder!` and `async_result!` take ownership of the variables
  they use. Pass a reference to keep using a variable afterwards.
- **Borrowing in `builder!`:** the rest of the block is a closure, so a lazy step
  cannot borrow a value from an earlier step, and a variable used inside a loop
  cannot be used again after it, unless it is `Copy` or a reference.
- **Validation:** `return!` needs a `Validation`, not a plain `Result`.
- **Parsers:** `ParseError` holds only a message, without a source position.
- **F# features:** `yield`, `use!`, `try`/`finally`, and custom operations are not
  implemented.

## More

- [Design notes][design]: how the macros expand, and how to write a builder.
- To run all checks when contributing: `just ci`.

Licensed under the MIT license.

[design]: https://github.com/dbrattli/letbang/blob/main/docs/design.md
[own-builder]: https://github.com/dbrattli/letbang/blob/main/docs/design.md#writing-a-builder
