# letbang: computation expressions for Rust

This repository is a small proof of concept for an idiomatic Rust DSL inspired
by F# computational expressions. It does **not** attempt to accept F# source
code or provide transparent F# compatibility.

## Accumulating errors with `and!`

`?` stops at the first error. With `ValidationBuilder`, bindings joined by
`and!` are independent: every one is checked, and all errors are reported.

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

The block produces a `Validation<T, E>`, an alias for `Result<T, Vec<E>>`.
`let!`, `and!`, and `do!` accept that or a plain `Result<T, E>`, so ordinary
functions work unchanged and blocks can be nested. `return!` takes only a
`Validation`.

Because both forms are accepted, the compiler sometimes needs help. If every
step returns a `Validation`, name the error type:
`ValidationBuilder::<&str>::new()`. A literal `Ok(1)` needs `Ok::<_, &str>(1)`.

Computations run in source order and cannot refer to each other's bindings. A
following `let!` can use all of them, and only runs if the whole group
succeeded.

`and!` lowers to the builder's `merge` method, which can come from the
`MergeBuilder` trait or be an inherent method. Of the provided builders,
`ValidationBuilder` has one, and so do the two async builders, which use it to
[run steps concurrently](#async-result-builder). Using `and!`
with another builder, or in `result!` and `option!`, is a compile error.

## Surface syntax

```rust
use letbang::result;

fn half(x: i32) -> Result<i32, &'static str> {
    if x % 2 == 0 {
        Ok(x / 2)
    } else {
        Err("odd number")
    }
}

let value = result! {
    let! a = half(8);
    let! b = half(a);
    return a + b;
};

assert_eq!(value, Ok(6));
```

The currently supported grammar is:

- `let! pattern = computation;`
- `and! pattern = computation;` directly after a `let!` or another `and!`
- `do! computation;`
- `return value;` as the final statement
- `return! computation;` as the final statement, returning the computation
  directly
- `while! condition { ... }`
- `for! pattern in iterable { ... }`
- `try! { ... } with pattern => { ... }` as the final statement

The `let!`, `and!`, `do!`, and `return` forms require semicolons; loops and `try!` use
braced bodies. Patterns are supported; `builder!` currently requires irrefutable
patterns because it binds the value inside a continuation. Handler patterns are
also irrefutable. Loop bodies support `let!`, `and!`, `do!`, and nested loops, but not
terminal `return`, `return!`, or `try!`. Both the protected body and handler of
`try!` must end in `return` or `return!`.

### Control flow inside expressions

Embedded expressions end up inside generated closures, where `?`, `return`,
`break`, `continue`, and `.await` would not refer to the enclosing function or
loop. They are therefore compile errors in all three macros, unless they stay
inside a closure, `async` block, or ordinary loop within the expression. Use
`let!` in place of `?`. The check cannot see into the arguments of other macros,
such as `vec![x?]`.

## Two lowering strategies

`result!` and `option!` use direct lowering. A binding becomes a `match` inside
a generated closure; an error or `None` returns from that closure. This is the
simplest implementation and does not need a builder trait.

`builder!` is an experiment in the other lowering strategy. It translates the
same kind of body into nested `Builder::bind` calls and a final
`Builder::return_` call, wrapped in `Delay`/`Run`. The `ResultBuilder`,
`OptionBuilder`, `StateBuilder`, `ParserBuilder`, and `AsyncResultBuilder`
implementations show that the surface grammar can be separated from the
internal representation. The user still writes a macro invocation wrapper; the
DSL is not magically valid in an unconstrained Rust expression position.

The builder interface currently requires copyable builders. The macro duplicates
the builder into nested `move` closures so lazy computations can own their
bindings. Its lifetime parameter also allows computations to capture borrowed
values.

```rust
use letbang::{builder, ResultBuilder};

let value = builder! {
    ResultBuilder::<&str>::new();
    let! a = half(8);
    let! b = half(a);
    return a + b;
};
```

Conceptually, the second example becomes:

```text
bind(half(8), |a| {
    bind(half(a), |b| {
        return_(a + b)
    })
})
```

That continuation-passing style is an implementation detail, not syntax that
the DSL author has to write.

## Procedural macro implementation

The workspace includes `letbang-macros`, a procedural-macro crate that parses
the DSL into an AST and generates either direct `match` expressions or nested
builder calls. The `letbang` crate reexports the macros, so the surface syntax
remains `result!`, `option!`, and `builder!`. Crate-name resolution is handled
for downstream users as well.

## Delay and Run

`builder!` wraps the translated body in `Builder::run` and `Builder::delay`.
`DeferredComputation` is a boxed `FnOnce` that produces the builder's computation.
Calling `run` invokes that deferred closure. `Result` and `Option` therefore
execute the body at `run`; `State`, `Parser`, and async computations still defer
their transitions or futures until they are run or polled.

## Loops

Direct `result!` and `option!` macros lower loops to Rust `while` and `for`
loops. An error or `None` in a loop body still exits the enclosing computation.

General builder lowering uses the explicit `Builder::for_` and
`Builder::while_` operations. Each iteration produces a unit computation, and
the continuation after the loop runs only after successful completion. The
provided builders preserve their usual behavior: `Result` and `Option`
short-circuit, `State` threads state, `Parser` threads remaining input, and
`AsyncResultBuilder` awaits each iteration sequentially. A `while!` condition is
an ordinary synchronous boolean expression, including for the async builder.

```rust
let value = result! {
    for! x in [2, 4] {
        let! _halved = half(x);
    }
    return 6;
};

assert_eq!(value, Ok(6));
```

## Try and with

`try!` protects a computational expression and runs a handler when its error
channel fails. The protected body and handler must produce the same computation
type and end in `return` or `return!`. For `Result`, the handler receives the
`Err` value; for `Option`, it receives `()` when the computation returns `None`.
A successful protected computation skips the handler.

```rust
let value = result! {
    try! {
        let! value = half(3);
        return value;
    } with error => {
        return if error == "odd number" { 7 } else { 8 };
    }
};

assert_eq!(value, Ok(7));
```

Builder lowering uses `Builder::try_with` and the builder's associated `Error`
type. `ParserBuilder` handlers receive the parse error and can start a new parser
at the original input. `StateBuilder` is infallible, so its handler is never
called. Async handlers are awaited without requiring a particular executor.

## State builder

`StateBuilder` demonstrates that the same lowering can thread state instead of
short-circuiting:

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

A `State` transition returns `(value, updated_state)`. These computations are
lazy and single-use because their transitions are `FnOnce`.

## Parser builder

`ParserBuilder` sequences borrowed-`&str` parsers and stops at the first error:

```rust
use letbang::{builder, ParseError, Parser, ParserBuilder};

let parser = builder! {
    ParserBuilder::new();
    let! first = Parser::new(|input: &str| {
        if let Some(remaining) = input.strip_prefix("a") {
            Ok(("a", remaining))
        } else {
            Err(ParseError::new("expected a"))
        }
    });
    let! second = Parser::new(|input: &str| {
        if let Some(remaining) = input.strip_prefix("b") {
            Ok(("b", remaining))
        } else {
            Err(ParseError::new("expected b"))
        }
    });
    return (first, second);
};

assert_eq!(parser.parse("ab!").unwrap(), (("a", "b"), "!"));
```

A successful parse returns `(value, remaining_input)`. `ParseError` currently
contains a human-readable message; source positions and richer errors are left
for a later iteration.

## Async result builder

`AsyncResultBuilder` uses standard `Future` types and is executor-agnostic; it
does not require Tokio. The tests use `futures::executor::block_on` to drive the
computations.

```rust
use futures::executor::block_on;
use letbang::{builder, AsyncResult, AsyncResultBuilder};

fn half(x: i32) -> AsyncResult<'static, i32, &'static str> {
    Box::pin(async move {
        if x % 2 == 0 {
            Ok(x / 2)
        } else {
            Err("odd number")
        }
    })
}

let computation = builder! {
    AsyncResultBuilder::<&str>::new();
    let! a = half(8);
    let! b = half(a);
    return a + b;
};

assert_eq!(block_on(computation), Ok(6));
```

Steps joined by `and!` run concurrently instead of one after another:

```rust
let computation = builder! {
    AsyncResultBuilder::<&str>::new();
    let! a = half(8);
    and! b = half(6);
    return a + b;
};

assert_eq!(block_on(computation), Ok(7));
```

Unlike `ValidationBuilder`, this stops at the first failure: that error is
returned and the unfinished steps are dropped, which cancels them at their
current `.await`. If several steps fail in the same poll, the first in source
order wins. The steps share one task, so they are concurrent but not parallel.

### Multi-threaded executors

`AsyncResult` is not `Send`, so `tokio::spawn` rejects it. Use
`SendAsyncResultBuilder` and `SendAsyncResult` there. They behave the same, but
everything the block captures or holds between steps must be `Send`.

The `Builder` trait cannot express that requirement, so this builder does not
implement it. `builder!` emits method calls such as `builder.bind(...)`, which
also accept inherent methods with stricter bounds. Your own builders can do the
same.

## Deliberately not implemented yet

This spike does not yet cover finalization or `yield`.
`Delay`/`Run` currently provide basic deferred execution; richer laziness and
finalization semantics remain open. Loops do not yet provide `break`/`continue`
or terminal returns from inside a loop body. Other async builders and
runtime-specific integrations are separate design questions.

Run the full workspace checks with:

```text
just ci
```
