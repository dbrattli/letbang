# Design notes

How the macros expand, and how to write your own builder. For usage, see the
[README](../README.md).

## Lowering strategies

`letbang-macros` parses a block into a small syntax tree, then generates code in
one of three ways.

**Direct lowering** is used by `result!`, `option!`, `validation!`, `async_result!`,
and `async_validation!`. Each binding becomes a `let` whose `match` returns early on an
`Err` or `None`. Loops become ordinary Rust loops. No builder is involved:

```text
let! a = half(8);         let a = match half(8) { Ok(value) => value,
                                                  Err(error) => return Err(error) };
return a + 1;             return Ok(a + 1);
```

The statements share one scope: an `async move` block for the async macros, and a
closure that runs at once for the others. Steps can therefore borrow earlier
values, and temporaries such as lock guards are dropped after each step. An
`async` block is already lazy, and the compiler works out whether its future is
`Send`.

With `and!`, `validation!` runs each step in a statement of its own and collects the
errors in one list, while `async_result!` joins the futures and awaits them together.
`async_validation!` does both: it awaits a join that also continues after a failure, and
then collects the errors.

A `result!` or `async_result!` block that starts with its return type also passes each
error through `From::from`. This is not the default, because the compiler could then no
longer infer the error type of a block from its steps, and never that of a `try!` body,
whose error only its handler sees. An `async` block cannot declare its return type, so
each `return` states it instead. Steps joined by `and!` are converted before the join,
which needs them to have one error type.

**Builder lowering** is used by `builder!`. Each step becomes a method call on the
builder, with the rest of the block as a closure:

```text
let! a = half(8);         builder.bind(half(8), move |a| {
let! b = half(a);             builder.bind(half(a), move |b| {
return a + b;                     builder.return_(a + b)
                              })
                          })
```

The closures in builder lowering are what let a builder control when, and how
often, the rest runs. The price is that values move into them, so lazy steps
cannot borrow from earlier ones. Prefer direct lowering for anything that only
exits early.

**Sequence lowering** is used by `seq!`. The block becomes an `async` block, since that
is the only stable way to write Rust code that pauses and resumes. Each `yield` leaves
its item in a slot and pauses, and the iterator polls the block to get the next one:

```text
for! n in 1..3 {          for n in 1..3 {
    yield n * 10;             let item = n * 10;
}                             slot.put(item).await;
                          }
```

No executor is involved. As in direct lowering, the statements share one scope, so they
can borrow earlier values. Each sequence allocates twice, however many items it has.

In every strategy, `?`, `return`, `break`, `continue`, and `.await` could act on
a scope the user never wrote. The macros reject them unless they stay within a
scope of their own.

## Builder operations

| Syntax | Expansion |
|---|---|
| `let` | an ordinary `let`, with no method call |
| a plain expression | an ordinary statement, with no method call |
| `let!`, `do!` | `bind(step, continuation)` |
| `let!` with `and!` | `bind(merge(first, second), continuation)` |
| `return` | `return_(value)` |
| `return!` | `return_from(computation)` |
| `for!` | `for_(items, body)`, then `bind` |
| `while!` | `while_(condition, body)`, then `bind` |
| `try!` | `try_with(delay(protected), handler)` |
| `match!` | `bind(step, continuation)`, with a `match` in the continuation |
| `if`, `match` | an ordinary `if` or `match`, then `bind` |
| `yield` | `yield_(value)` |
| `yield!` | `yield_from(items)` |
| the whole block | `run(delay(body))` |

Larger `and!` groups nest to the right, so `a, b, c` becomes
`merge(a, merge(b, c))`. Type annotations end up on ordinary `let` statements at
the start of the continuation. For `do!`, the continuation requires the value to be
`()`, so that no value is lost by accident. Loop bodies end in
`return_(())`, and so do blocks that leave out their final `return ();`.

### Conditions

The branches of an `if` or `match` are computations of `()`, like loop bodies, and
the rest of the block follows with `bind`. Branches that `return` have another type,
so they leave the generated closure with an ordinary Rust `return` instead:

```text
if done {                 let chosen = if done {
    return 0;                 return builder.return_(0);
} else {                  } else {
    do! save(8);              builder.bind(save(8), move |()| builder.return_(()))
}                         };
return 1;                 builder.bind(chosen, move |_| builder.return_(1))
```

If the other branches are empty, as in `if done { return 0; }`, there is nothing to
bind, and the rest simply follows the `if`.

### Sequences

A block that contains `yield` or `yield!`, also inside a loop or `try!`, produces a
sequence and not a single value. That changes how its parts are joined:

- A `yield`, `yield!`, loop, `if`, or `match` is followed by `combine(first, delay(rest))`, where
  other blocks use `bind`. The delay means that the rest starts only when the
  consumer has taken everything from the first part.
- Loop bodies, branches, and blocks that do not end in one of those, end in `zero()` and not in
  `return_(())`.

```text
yield 1;                  builder.combine(builder.yield_(1), builder.delay(move || {
yield 2;                      builder.yield_(2)
                          }))
```

What `combine` means is up to the builder. For a parser it can be a choice, where
the second part is tried if the first fails, as in
[`parser_builder`](../examples/parser_builder.rs).

There is no trait for these methods, because `Builder` requires loops whose bodies
produce `()`. [`seq_builder`](../examples/seq_builder.rs) defines them as inherent
methods.

## Laziness

`delay` and `run` let a builder decide when a block starts:

- **A lazy builder** makes the delayed block an ordinary computation that starts the
  block when it is used, and `run` returns it unchanged. The parser and state
  [examples](../examples) do this, so not even the first step runs early.
- **An eager builder** stores the block, and `run` calls it. `ResultBuilder` and
  `OptionBuilder` do this.

The protected body of `try!` is delayed too, so that a builder can start it inside
`try_with`. Loop bodies and the rest of a block are closures already.

## Traits or inherent methods

The macro emits `builder.bind(...)`, not `Builder::bind(builder, ...)`, so a
builder can provide its operations in two ways:

- **Implementing `Builder`**, and `MergeBuilder` for `and!`. Code that is generic
  over builders can then use it.
- **Inherent methods.** These can have stricter or looser bounds than the trait,
  and apart from `delay` and `run`, which every block uses, only the operations
  you need have to exist. Using a missing one is a "no method" error.

In the trait, `return_from` returns the computation unchanged unless a builder
overrides it. An inherent builder must define it to allow `return!`.

If a builder has both, inherent methods win. A builder whose closures must be
`Send` needs inherent methods, because the trait cannot require it.

`and!` is separate from `Builder` so that a builder which cannot combine
independent steps rejects it, instead of silently running them in sequence.

## Writing a builder

This builder collects a log next to each value. It supports `let!`, `do!`,
`return`, and `return!`, and nothing else:

```rust
use letbang::builder;

type Logged<T> = (T, Vec<String>);

#[derive(Clone, Copy)]
struct LogBuilder;

impl LogBuilder {
    fn bind<T, U>(self, step: Logged<T>, next: impl FnOnce(T) -> Logged<U>) -> Logged<U> {
        let (value, mut log) = step;
        let (result, more) = next(value);
        log.extend(more);
        (result, log)
    }

    fn return_<T>(self, value: T) -> Logged<T> {
        (value, Vec::new())
    }

    fn return_from<T>(self, computation: Logged<T>) -> Logged<T> {
        computation
    }

    fn delay<T, F: FnOnce() -> Logged<T>>(self, body: F) -> F {
        body
    }

    fn run<T>(self, body: impl FnOnce() -> Logged<T>) -> Logged<T> {
        body()
    }
}

fn double(x: i32) -> Logged<i32> {
    (x * 2, vec![format!("doubled {x}")])
}

let (value, log) = builder! {
    LogBuilder;
    let! a = double(1);
    let! b = double(a);
    return! double(a + b);
};

assert_eq!(value, 12);
assert_eq!(log, ["doubled 1", "doubled 2", "doubled 6"]);
```

- **`Copy` is required**, because the macro uses the builder inside nested `move`
  closures.
- **Continuations run once**, so `bind` can take `FnOnce`. Loop bodies run
  repeatedly, so `for_` and `while_` need `FnMut`.

For builders that implement the traits, see [`parser_builder`][parser],
[`state_builder`][state], and [`validation_builder`][validation] in the examples.

[parser]: ../examples/parser_builder.rs
[state]: ../examples/state_builder.rs
[validation]: ../examples/validation_builder.rs

## Differences from F#

[The F# Computation Expression Zoo][ce-zoo] describes the translation that F#
uses. `builder!` differs from it in a few ways:

- **`return` ends the block.** In F#, a parser can `return` several alternatives
  and `Combine` them. Here, use `yield` and `yield!` for that.
- **Blocks without `yield` use `bind` and `return_(())`**, where F# uses `Combine` and
  `Zero`. For monads, these are equivalent.
- **`and!` always needs `bind`.** There is no `Map` for builders that have `merge` but
  no `bind`, such as forms whose structure is known before they run.
- **`delay` and `run` are required.** F# leaves them out if a builder lacks them.
- **`while!` takes an ordinary `bool`**, like `while` in F#, where `while!` takes a
  computation of one. `for!` is `for` in F#.

[ce-zoo]: https://tomasp.net/academic/papers/computation-zoo/computation-zoo.pdf

## Open questions

- `try`/`finally` and custom operations.
- `break`, `continue`, and early `return` in `for!` and `while!`.
