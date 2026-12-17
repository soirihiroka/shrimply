# Functions

Give a function typed parameters and a return type, then call it by name or
with [XML tag syntax](syntax.md#xml-tag-syntax).

```ebi-demo
fn double(value: Number): Number { return value * 2 }
double(21)
```

Generic functions support type parameter defaults (`<T = Data>`) and
constraints (`<T: Numeric>`). Pass type arguments in declaration order
or name them, as in `choose<Right = String>(...)`. Positional arguments
precede named ones. A type argument you omit can still be inferred or use
its declared default. Generic type aliases accept named arguments too.

## Pure functions and capabilities

Functions are pure by default: they can read their arguments, immutable outer
`let` values, and pure helpers, and they can mutate local scratch variables.
Reading or writing outer state, taking live signals, or performing external
reads requires explicit capabilities on the declaration:

```ebi
let offset = 2
fn double(value: Number): Number { return value * 2 + offset }

mut count = 0
fn<ref> current_count(): Number { return count }
fn<mut, ref> increment(): Unit { count = count + 1 }
fn introduction(): Animation { return wait(2s) }
```

- `mut` permits mutable parameters and observable writes.
- `sig` permits live signal parameters and signal returns.
- `ref` permits reading outer mutable/signal state or external resources.

Capabilities are part of a function's type (such as `fn (value: Number): Number`
or `fn<ref> (): Number`), and a caller must permit every capability required by
its callees. Boolean `assert(condition, message=...)` and read-only data
queries are pure.

## Signal parameters and returns

A regular parameter samples the current value at call time. Mark a parameter
and return type with `sig` (and give the function the `<sig>` capability) to
keep values live:

```ebi
fn<sig> twice(sig value: Number): sig Number {
    return value * 2
}

mut count = 1
sig doubled = twice(count)
let saved = doubled
count = 2
assert(doubled == 4)
assert(saved == 2)
```

A `sig` parameter also accepts constants. Write `: sig List<Number>` to return
a live list.

## Anonymous functions

Anonymous functions use the same typed parameter and return syntax and capture
lexical bindings:

```ebi-demo
let double = fn (value: Number): Number { return value * 2 }
let answers = [1, 2, 3].map(fn (value: Number): Number {
    return double(value)
})
answers
```

## Partial application

Supply one or more named arguments to a single-clause function while leaving at
least one required argument open to create a new function for the remaining
parameters. Ebi type-checks the bound arguments immediately. Once all required
arguments are supplied, Ebi calls the function and fills any omitted optional
parameters with their defaults.

```ebi-demo
fn shift(value: Number, offset: Number): Number {
    return value + offset
}

let plus_two = shift(offset = 2)
let operations = { shift = plus_two }
let values = [1, 2, 3].map(operations.shift)
values
```

Ordinary bound arguments are sampled when the partial function is created,
while bound `sig` parameters stay live. Partial functions can be passed as
arguments, returned, stored in records or lists, or passed to
[GPU Shaders](graphics/shaders.md).

## Guarded function clauses

A function can declare multiple disjoint clauses selected by string literals or
numeric refinements:

```ebi-demo
fn delay(time: "1s"): Duration { return 1s }
fn delay(time: "2s"): Duration { return 2s }

fn repetitions(count: Int < 1): Duration { return 0s }
fn repetitions(count: Int >= 1): Duration { return count * 1s }

delay("1s") + repetitions(3)
```

`Int` is an integer refinement of `Number`. Comparisons require matching units
(such as `Duration <= 1s`). Clause domains must be provably disjoint; overlapping
clauses are a compile error rather than resolved by source order.

## Function documentation

Put consecutive `#` or `##` comment lines directly above a function declaration
to document it. The language server renders the Markdown summary in hover,
completion, and signature help. Use `@param` for parameters, `@returns` for the
result, and `@example` for examples:

```ebi
## Offset a position by the scene margin.
## @param position - The original horizontal position.
## @returns The position with the margin added.
fn inset(position: Length): Length { return position + 8pt }
```

Write separate doc comments above overload clauses to describe each clause.
