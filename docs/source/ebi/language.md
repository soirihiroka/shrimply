# Language Reference

## Syntax basics

* Blocks use braces `{ ... }`. Indentation is cosmetic. End a statement
  with a semicolon or a newline where the next token cannot continue it.
  A new line starting with `(` or `[` can continue a call or index
  expression. Use a semicolon to start a separate statement there.
* Keep a return value on the same line as `return`, or open a parenthesis
  on that line for a multiline value. A bare return produces `Unit`.
* Conditions can use `if ready { ... }` or `if (ready) { ... }`.
  Chain branches with `else if`. Use `ready ? 1 : 0` to choose a value.
  Only the selected branch runs. A nested conditional such as
  `a ? 1 : b ? 2 : 3` groups as `a ? 1 : (b ? 2 : 3)`.
* Comments begin with `#` outside strings and run to the end of the line.
  (Hex colors must be quoted: `Color("#3584e4")`.)
* Named arguments and record values use `=` (`wait(duration=1s)`,
  `{ field = value }`). Colons declare types (`name: Type`) and separate
  dictionary entries (`{"key": value}`).
* Standard names are protected and shadowing enclosing bindings is an error.
* `"home" / "user"` joins path segments using the host platform's path rules.
  It produces `"home/user"` on Unix and `home\user` on Windows.

## Bindings and reactivity

`let` stores an immutable snapshot, `mut` declares a writable cell, and
`sig` declares a lazily evaluated derived signal:

```ebi
mut a = 1
sig b = a * 2
let saved = b
a = 2
assert(b == 4)
assert(saved == 2)
```

Element attributes retain expressions that depend on `mut` cells or
`sig` values, so animating a cell with `animate(cell, to=..., duration=...)`
updates every dependent property smoothly:

```ebi-demo
mut phase = 0deg
sig size = 100pt + sin(phase) * 25pt
let square = <Box width={size} height={size} radius={size / 6} fill="light1"
    x_align={Align.Center} y_align={Align.Center}/>
<Animation>
    {square}
    {animate(phase, to=1800deg, duration=10s, ease="linear")}
    {wait(10s)}
</Animation>
```

`Label` and `Text` accept signals for text, font, font size, fill,
alignment, and transforms (animate `scale` rather than continuously changing
`font_size` when layout can stay fixed):

```ebi-demo
mut count = 0
mut typeface = Font(["sans-serif"])
let title = <Label font={typeface} font_size={24pt}>Count = {count:.0f}</Label>
<Animation>
    {title}
    {animate(count, to=10, duration=1s, ease="linear")}
</Animation>
typeface = Font(["monospace"])
wait(1s)
```

Signal expressions must be pure. Dependency cycles and overlapping writers to
the same cell are errors.

## Strings and formatting

Ordinary strings interpolate expressions and Python-style format specifications
without an `f` prefix. Raw `r"..."` strings keep braces literal while
retaining standard escapes (`\n`, `\"`). Double braces write literal
braces. Triple quotes (`"""..."""` / `'''...'''`) preserve multiline text.

```ebi
let num = 42
let binary = "bits={num:08b}"
let fraction = "share={0.125:.1%}"
let literal = r"{this is literal text}"
mut count = 1
sig caption = "count={count}"
count = 2
assert(caption == "count=2")
```

`str(value, format="08b")` uses the same formatter (supporting `b`, `o`,
`x`, `X`, `d`, `c`, `f`, `F`, `e`, `E`, `g`, `G`, `%`,
`conversion="s"|"r"|"a"`, alignment/fill, sign, and precision; locale `n`
is rejected).

Use `text.len()` or `len(text)` to count Unicode scalar values. Strings
support `trim()`, `split(separator)`, and `replace(from, to)`. Split keeps empty
pieces and requires a nonempty separator. Use `pad_start(width, fill?)`,
`pad_end(width, fill?)`, or `pad_center(width, fill?)` for a minimum width
measured in Unicode scalar values. Fill is one character and defaults to a
space. Use `"home" / "user"` to join filesystem paths with the host's native
path rules.

## Receiver methods for values

`value.len()` and `len(value)` are equivalent for strings, lists, arrays,
dictionaries, data objects and arrays, DataFrames, and series. Collection
lookups also use receiver syntax, such as `items.get(0)` and `data.keys()`.
Use `option.unwrap(default)` to get a value or its fallback.

List edits such as `items.append(value)`, `items.pop()`, and
`items.replace_at(index, value)` return the updated list. For example,
`[1, 2].append(3).len()` returns `3`.

## Types, records, enums, and unions

Built-in types include `Number`, `Bool`, `String`, `Color`, numeric
units, `Fraction`, `Element`, `Font`, `List<T, N>`, `Option<T>`,
`Array<T>`, `Dict`, `Data`, records, and enums.

Function calls try a direct match first. If needed, each argument can use
one supported scalar cast. For example, a `Number` parameter can parse
`"1.5"` using the same conversion as `float("1.5")`. An invalid
string reports a conversion error.

A `Duration` becomes its exact value in seconds when passed to a `Number`
parameter or returned from a `Number` expression.
Mixed arithmetic such as `2 + 500ms` and comparisons such as `500ms < 1`
also use seconds. Multiplication by a number scales a duration, and dividing
two durations gives a unitless ratio. A `Number` passed to a `Duration`
parameter is interpreted as seconds, so `wait(0.5)` waits 500 milliseconds. A `Number` or
`Duration` passed to a `String` parameter uses the same formatting
as `str(value)`, so `500ms` becomes `"500ms"`. If two clauses need
the same number of casts, Ebi prefers the one that needs fewer string conversions.

Default duration text uses seconds and milliseconds, such as `"1s"`
and `"1s500ms"`. Values between millisecond boundaries use exact
fractional seconds, such as `"1/3s"`.

Use `float(value)` to produce a `Number` explicitly. It parses
decimal strings and converts durations to seconds. `int(value)` parses
integer strings and truncates numeric inputs toward zero. Both accept
duration strings such as `"1s500ms"` and convert
booleans to 0 or 1. `bool(value)` accepts numeric zero and nonzero values
as false and true, and parses strings such as `"false"` and `"true"`.
Use `str(value)` to convert these values to text.

Use `Duration(value)` to convert a number or fraction of seconds, or to
parse unit-bearing text. For example, `Duration("1s500ms")` equals
`1500ms` exactly. Use `try_int`, `try_float`, `try_bool`, or
`try_duration` to get an `Option` when input may fail to parse.

Record types are structural and compose with `&` and `-`:

```ebi
type RunInfo = { run: String, n: Number }
type Measurements = { x: Number, y: Number }
type Sample = RunInfo & Measurements
type Coordinates = Sample - RunInfo
```

Generic functions and aliases support defaults (`<T = Data>`) and constraints
(`<T: Numeric>`). Enums support payloads and exhaustive `match` with
`case Variant(binding) { ... }`.

String literal unions define closed choices:

```ebi
type Variant = "before" | "after"
fn select_variant(variant: Variant): Variant { return variant }
let selected = select_variant("before")
```

## Match statements

Use `match` to branch on a string or enum value. Each `case` has a block,
and only the matching block runs. Use a final `case _` for any remaining
values. For a string without a fixed set of values, a fallback is required.

```ebi
fn priority(status: String): Number {
    match status {
        case "urgent" { return 0 }
        case "normal" { return 1 }
        case _ { return 2 }
    }
}
```

## Units, exact math, and matrices

* **Exact arithmetic**: numbers and time use checked rational arithmetic (no
  floating-point drift in timelines). `Fraction(num, den)` exposes
  `.numerator` and `.denominator`.
* **Durations**: `0.5s`, `250ms`, `7m`, `4m1s`, `1s250ms` (compound
  units in decreasing `m`, `s`, `ms` order).
* **Layout & angles**: `pt`, `px` (`96px == 72pt`), `%`, `deg`.
  Mismatched units fail explicitly.
* **Vectors & matrices**: numeric Lists support pointwise arithmetic, `dot`,
  `norm`, `cross`, and `concat(a, b)`. Row-major nested Lists
  (`List<List<Number, 3>, 2>`) support matrix `*`, `transpose`, and
  `inverse` (up to 64×64).

## Reflected inputs

`reflect(default, key=..., label=...)` exposes a typed runtime input at
module scope:

```ebi
let color1 = reflect(Color(), label="Display Color")
let accent = reflect(Color("blue3"), key="palette.accent", label="Accent Color")
let optional_count: Option<Number> = reflect(None)
let style = { fill=reflect(Color()), radius=reflect(12pt) }
```

* Default keys are `relative/file.ebi::variable_name` (plus nested field
  paths such as `style.fill`). Explicit `key="..."` stays stable across
  variable renames; duplicate keys fail.
* `reflect` must run once at module scope (not inside helpers, loops,
  branches, or signal initializers).

## Loops and modules

* `for item in collection { ... }` and `repeat count { ... }` run bounded
  preparation loops; recursion is rejected.
* `import "./theme" as theme` imports relative, cycle-checked modules.
  Imported modules never play animations automatically.

See [Functions, Signals, and Lists](functions.md) for function capabilities, anonymous functions, guarded
clauses, and list methods.
