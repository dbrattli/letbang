# letbang: validation that reports every error

`?` stops at the first error, but a form, a configuration file, or a command line should
report all of them. `letbang` checks independent steps together and collects their errors,
in ordinary and async code:

```rust
use letbang::validation;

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

let person = validation! {
    let! name = name("");
    and! age = age("old");
    return (name, age);
};

assert_eq!(person, Err(vec!["name is empty", "age is not a number"]));
```

`let!` runs a step and `and!` joins an independent one, so both problems are reported. The
syntax comes from F# computation expressions, and there are [other blocks](#other-blocks)
for more than validation.

`letbang` is experimental, and its API may change between releases. It borrows
ideas from F#, but does not accept F# source code.

## Install

```sh
cargo add letbang
```

It needs Rust 1.85 or later.

The macros are a default feature. If you only need the functions for validation, such as
[`validate_all`](#validation) and [`at`](#naming-the-field), leave the macros out to avoid
most dependencies:

```sh
cargo add letbang --no-default-features
```

## Validation

In a `validation!` block, steps joined by `and!` are all checked, and their errors
are collected in source order. They cannot use each other's values. A later `let!`
can use all of them, and only runs if they all succeeded.

The block produces a `Validation<T, E>`, an alias for `Result<T, Vec<E>>`. Steps
can return that or a plain `Result<T, E>`, so ordinary functions work unchanged
and validations can be nested.

Because both forms are accepted, the compiler sometimes needs help:

- If every step returns a `Validation`, name the error type of the result:
  `let person: Validation<_, &str> = validation! { ... };`.
- A literal `Ok(1)` as a step needs `Ok::<_, &str>(1)`.

To check every item of a list, use `validate_all`. It returns the values, or the
errors of all items that fail, and works as a step:

```rust
use letbang::{validate_all, validation, Validation};

fn title(input: &str) -> Result<&str, String> {
    if input.is_empty() {
        Err("title is empty".to_owned())
    } else {
        Ok(input)
    }
}

fn tag(input: &str) -> Result<&str, String> {
    if input.contains(' ') {
        Err(format!("tag `{input}` has a space"))
    } else {
        Ok(input)
    }
}

let post = validation! {
    let! title = title("");
    and! tags = validate_all(["rust", "f sharp", "c e"], tag);
    return (title, tags);
};

assert_eq!(
    post,
    Err(vec![
        "title is empty".to_owned(),
        "tag `f sharp` has a space".to_owned(),
        "tag `c e` has a space".to_owned(),
    ])
);
```

In an ordinary function that returns a `Validation`, `into_validation` turns a
`Result<T, E>` into one, so that `?` works with a single error:

```rust
use letbang::{into_validation, validate_all, Validation};

fn header(line: Option<&str>) -> Result<&str, String> {
    line.ok_or_else(|| "file is empty".to_owned())
}

fn number(line: &str) -> Result<i32, String> {
    line.parse().map_err(|_| format!("`{line}` is not a number"))
}

fn column(text: &str) -> Validation<(&str, Vec<i32>), String> {
    let mut lines = text.lines();
    let header = into_validation(header(lines.next()))?;
    let numbers = validate_all(lines, number)?;
    Ok((header, numbers))
}

assert_eq!(column("age\n36"), Ok(("age", vec![36])));
assert_eq!(column(""), Err(vec!["file is empty".to_owned()]));
```

### Naming the field

To tell which part of the input each error is about, wrap a check in `at`. Errors that
already have a path, from a nested block or a list, get a longer one with `within`:

```rust
use letbang::{at, validate_all, validation, within, Located, Validation};

fn required(input: &str) -> Result<&str, String> {
    if input.is_empty() {
        Err("is empty".to_owned())
    } else {
        Ok(input)
    }
}

fn post<'a>(title: &'a str, tags: &[&'a str]) -> Validation<(&'a str, Vec<&'a str>), Located<String>> {
    validation! {
        let! title = at("title", required(title));
        and! tags = within("tags", validate_all(tags.iter().enumerate(), |(index, tag)| {
            at(index, required(tag))
        }));
        return (title, tags);
    }
}

let errors = post("", &["rust", ""]).unwrap_err();
let messages: Vec<_> = errors.iter().map(|error| error.to_string()).collect();

assert_eq!(messages, ["title: is empty", "tags[1]: is empty"]);
```

A `Located` error has the original `error` and its `path`, whose segments can be used to
match errors with the fields of a form. For an error about the input as a whole, such as
two passwords that differ, use `Located::whole`. An asynchronous check is wrapped as in
`async { at("name", free_name(name).await) }`.

Since `at` and `within` return a `Validation`, a block where every step uses them needs its
error type named, as the signature of `post` does.

### Async validation

`async_validation!` is `validation!` for asynchronous steps. Those joined by `and!`
run concurrently, and all of them finish, so that every error is collected:

```rust
use futures::executor::block_on;
use letbang::async_validation;

async fn free_name(name: &str) -> Result<String, String> {
    match name {
        "ada" => Err(format!("{name} is taken")),
        _ => Ok(name.to_owned()),
    }
}

async fn free_email(email: &str) -> Result<String, String> {
    match email {
        "ada@example.com" => Err(format!("{email} is in use")),
        _ => Ok(email.to_owned()),
    }
}

let account = async_validation! {
    let! name = free_name("ada");
    and! email = free_email("ada@example.com");
    return (name, email);
};

assert_eq!(
    block_on(account),
    Err(vec!["ada is taken".to_owned(), "ada@example.com is in use".to_owned()])
);
```

To check every item of a list concurrently, use `validate_all_async`, which is
`validate_all` for an asynchronous check:

```rust
use futures::executor::block_on;
use letbang::{async_validation, validate_all_async};

async fn free_name(name: &str) -> Result<&str, String> {
    match name {
        "ada" => Err(format!("{name} is taken")),
        _ => Ok(name),
    }
}

async fn free_email(email: &str) -> Result<&str, String> {
    match email {
        "ada@example.com" => Err(format!("{email} is in use")),
        _ => Ok(email),
    }
}

let account = async_validation! {
    let! name = free_name("ada");
    and! emails = validate_all_async(["ada@example.com", "ada@example.org"], free_email);
    return (name, emails);
};

assert_eq!(
    block_on(account),
    Err(vec!["ada is taken".to_owned(), "ada@example.com is in use".to_owned()])
);
```

Every check starts at once, so split a long list into parts if the checks use a limited
resource, such as connections.

A step that is not asynchronous can be wrapped in `std::future::ready`.

Nothing runs until the future is awaited, and it works with any executor. Like `async move`,
the block takes ownership of the variables it uses. Its future is `Send` when everything it
holds across an `.await` is, so it works with `tokio::spawn`. All steps share one task, so
they are concurrent but not parallel.

## Other blocks

The same syntax works for more than validation:

| Macro | Each step is a | Behavior | `and!` |
|---|---|---|---|
| `validation!` | `Result<T, E>` or `Validation<T, E>` | Collects errors | Checks every step |
| `async_validation!` | Future of either of those | Awaits steps, collects errors | Runs every step concurrently |
| `async_result!` | Future of a `Result<T, E>` | Awaits steps, stops at the first `Err` | Runs steps concurrently |
| `result!` | `Result<T, E>` | Stops at the first `Err` | No |
| `option!` | `Option<T>` | Stops at the first `None` | No |
| `seq!` | | Produces a lazy [sequence](#sequences) of items | No |
| `builder!` | Your choice | [Your own](#your-own) kind of block | If the builder supports it |

`builder!` starts with a builder, followed by the steps, and has a few more
[limitations](#limitations). The library includes only `ResultBuilder` and
`OptionBuilder`, which match `result!` and `option!`, for code that is generic over
builders.

### Results and options

**Prefer `?` to `result!` and `option!`.** It does the same with less syntax and fewer
[limitations](#limitations). The blocks are for when `?` would leave too much: they stop at
the first failure without returning from the function around them, and a `try!` can
[recover from it](#syntax).

#### Mixed error types

All steps of a `result!` or `async_result!` block have the same error type. To mix
them, start the block with its return type. The error of each step is then converted
with `From`, as `?` does:

```rust
use letbang::result;
use std::num::{ParseFloatError, ParseIntError};

#[derive(Debug, PartialEq)]
enum OrderError {
    Count(ParseIntError),
    Price(ParseFloatError),
}

impl From<ParseIntError> for OrderError {
    fn from(error: ParseIntError) -> Self {
        Self::Count(error)
    }
}

impl From<ParseFloatError> for OrderError {
    fn from(error: ParseFloatError) -> Self {
        Self::Price(error)
    }
}

let total = |count: &str, price: &str| result! {
    -> Result<_, OrderError>;
    let! count = count.parse::<u32>();
    let! price = price.parse::<f64>();
    return f64::from(count) * price;
};

assert_eq!(total("2", "1.5"), Ok(3.0));
assert!(matches!(total("two", "1.5"), Err(OrderError::Count(_))));
```

The type can be any alias of `Result`, such as `std::io::Result<_>`, and its error can
be a `Box<dyn Error>`. In a `try!`, the handler receives the converted error. As with
`?`, a literal `Ok(1)` as a step needs its error type, as in `Ok::<_, OrderError>(1)`.

### Async results

`async_result!` runs asynchronous steps in order, or concurrently with `and!`, and stops at
the first error. For a single group of concurrent steps, `try_join!` from `futures` or
`tokio` does the same. The block is for mixing such groups with steps that depend on them.
Steps can borrow values from earlier steps:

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
source order wins. In everything else, the block runs like
[`async_validation!`](#async-validation).

### Sequences

`seq!` writes an iterator as a block that yields its items. It runs only as far as
items are requested, so a sequence can be infinite:

```rust
use letbang::seq;

fn collatz(start: u64) -> impl Iterator<Item = u64> {
    seq! {
        let mut n = start;
        while! n != 1 {
            yield n;
            n = if n % 2 == 0 { n / 2 } else { 3 * n + 1 };
        }
        yield 1;
    }
}

assert_eq!(collatz(6).collect::<Vec<_>>(), [6, 3, 10, 5, 16, 8, 4, 2, 1]);
```

`yield!` produces every item of another iterator. A function that calls itself this
way must return a `Box<dyn Iterator<Item = T>>`. There are no steps to run, so
`let!`, `do!`, `return`, and `try!` are not available. A sequence is `Send` when
everything it holds is.

Pausing takes some nanoseconds for each item, so prefer a plain iterator chain where
the work for each item is tiny and speed matters.

### Your own

A builder is a type with a method for each form that its blocks use. The
repository has complete examples:

- [`parser_builder`][parser-example] parses text, by implementing the `Builder`
  trait, and uses `yield` for alternatives.
- [`seq_builder`][seq-example] produces lazy sequences with `yield`, using inherent
  methods.
- [`state_builder`][state-example] threads state through the steps, by implementing
  the `Builder` trait.
- [`validation_builder`][validation-example] supports `and!`, by implementing
  `MergeBuilder`.

The [design notes][own-builder] explain which method each form calls, and show a
smaller builder without the traits.

## Syntax

| Form | Meaning |
|---|---|
| `-> Result<_, Error>;` | Convert the errors of steps; only first in `result!` and `async_result!` |
| `let pattern = value;` | Bind an ordinary value |
| `let! pattern = step;` | Run a step and bind its value |
| `and! pattern = step;` | Bind an independent step; must follow a `let!` or `and!` |
| `do! step;` | Run a step whose value is `()`; use `let! _ = step;` to ignore another value |
| `for! pattern in items { ... }` | Repeat the body for each item |
| `while! condition { ... }` | Repeat the body while a `bool` expression is true |
| `if condition { ... } else { ... }` | Choose which steps to run; `else if` and `if let` work too |
| `match value { pattern => { ... } }` | Choose by pattern; each arm needs braces |
| `match! step { pattern => { ... } }` | Run a step and choose by its value |
| `expression;` | Run ordinary code whose value is `()`, such as `println!("...")` |
| `yield value;` | Produce an item, in `seq!` and builders for sequences |
| `yield! items;` | Produce every item of a sequence |
| `return value;` | Finish with a value |
| `return! step;` | Finish with a step's own result |
| `try! { ... } with pattern => { ... }` | Finish with a block, or a handler if it fails |

A block ends with `return`, `return!`, or `try!`, and so do both parts of a
`try!`. A block whose value is `()` can leave out a final `return ();`, unless it
ends in a `let` or `let!`. A block that uses `yield` can end anywhere. An `if` or `match` can also `return` early,
but not from inside a loop: loop bodies can contain everything except `return`,
`return!`, and `try!`.
Bindings can have a type, as in `let! x: i32 = step;`.

A handler can pass an error on with `return! Err(error);`, like `reraise ()` in F#. In
an async block, that is `return! ready(Err(error));`, with `std::future::ready`.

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
    for! x in [2, 3, 4] {
        if x != 3 {
            let! _ = half(x);
        }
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
- **Statements:** items such as `use` and `fn`, and ordinary `for`, `while`, and
  `loop` without a final `;`, must be inside braces, as in `{ ... };`.
- **Control flow:** `?`, `return`, `break`, `continue`, and `.await` cannot leave
  an expression inside a block, and are compile errors. Use `let!` in place of
  `?`, with a [return type](#mixed-error-types) to convert errors. They still work within a closure, `async` block, or ordinary loop. The
  check cannot see into the arguments of other macros, such as `vec![x?]`.
- **Negation:** a macro cannot see spaces, so `match !x`, `return !x`, and
  `yield !x` mean `match! x`, `return! x`, and `yield! x`. Write `match (!x)`.
- **Loops:** `for!` and `while!` have no `break`, `continue`, or early `return`.
- **Captures:** `builder!`, `seq!`, `async_result!`, and `async_validation!` take
  ownership of the variables they use. Pass a reference to keep using a variable afterwards.
  Changing a captured number in a `builder!` loop only changes a copy; use a `Cell`.
- **Borrowing in `builder!`:** the rest of the block is a closure, so a lazy step
  cannot borrow a value from an earlier step. A variable used inside a loop cannot
  be used again after it, nor one used in a `try!` body in its handler, unless it
  is `Copy` or a reference.
- **Validation in loops:** a failure stops the loop, so later items are not
  checked. Use `validate_all` or `validate_all_async` to check them all.
- **Partial returns in `builder!`:** a branch of an `if` or `match` must either always `return`
  or never do so.
- **Long `builder!` blocks:** steps nest, so a block with more than about 125 of
  them reaches the compiler's recursion limit. Split it, or raise the limit with
  `#![recursion_limit = "256"]` at the top of your crate.
- **Resources:** there is no `use!`, since Rust drops a value at the end of its block.
  Give it a name, as in `let! _guard = step;`, because `let! _ = step;` drops it at once.
- **F# features:** `try`/`finally` and custom operations are not implemented.
  `while!` takes an ordinary `bool`, not a computation of one. The
  design notes list the [differences for builders][fsharp-differences].

## More

- [Design notes][design]: how the macros expand, and how to write a builder.
- [Changelog][changelog]: what changed in each release.
- To run all checks when contributing: `just ci`.

## Credits

`letbang` is inspired by [computation expressions][fsharp-ce] in F#, which are
the source of most of its syntax and of the builder model behind `builder!`. The
paper [The F# Computation Expression Zoo][ce-zoo] by Tomas Petricek and Don Syme
relates them to abstractions such as monoids, monads, and applicative functors.

`async_validation!` and `validate_all` borrow ideas from
[FsToolkit.ErrorHandling][fstoolkit], an F# library for error handling.

Licensed under the MIT license.

[fsharp-ce]: https://learn.microsoft.com/en-us/dotnet/fsharp/language-reference/computation-expressions
[fstoolkit]: https://demystifyfp.gitbook.io/fstoolkit-errorhandling
[ce-zoo]: https://tomasp.net/academic/papers/computation-zoo/computation-zoo.pdf
[changelog]: https://github.com/dbrattli/letbang/blob/main/CHANGELOG.md
[design]: https://github.com/dbrattli/letbang/blob/main/docs/design.md
[fsharp-differences]: https://github.com/dbrattli/letbang/blob/main/docs/design.md#differences-from-f
[own-builder]: https://github.com/dbrattli/letbang/blob/main/docs/design.md#writing-a-builder
[parser-example]: https://github.com/dbrattli/letbang/blob/main/examples/parser_builder.rs
[seq-example]: https://github.com/dbrattli/letbang/blob/main/examples/seq_builder.rs
[state-example]: https://github.com/dbrattli/letbang/blob/main/examples/state_builder.rs
[validation-example]: https://github.com/dbrattli/letbang/blob/main/examples/validation_builder.rs
