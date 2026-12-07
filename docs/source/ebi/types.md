# Data Types

Built-in types include `Number`, `Bool`, `String`, `Color`, numeric units,
`Fraction`, `Element`, `Font`, `Random`, `Option<T>`, `List<T, N>`, `Array<T>`,
`Dict`, `Data`, `DataFrame`, `Curve`, `Texture`, records, enums, and literal
unions.

Detailed APIs for compound and domain types:

- [Collections](types/collections.md) — `List<T, N>`, slicing, `Array<T>`, `Dict`, `Counter`, `ChainMap`, and `OrderedDict`
- [DataFrames and SQL](types/dataframes-and-sql.md) — `DataFrame`, `Series`, and typed `query<T>` SQL queries
- [Colors](types/colors.md) — color spaces, mixing, perceptual adjustments, and conversions
- [Curves](types/curves.md) — keyframed curves and geometric paths
- [Textures](types/textures.md) — `Texture` creation, filters, masks, and compositing

## Numbers, units, and exact math

- **Exact arithmetic:** numbers and time use checked rational arithmetic so
  timelines never accumulate floating-point drift. `Fraction(num, den)` exposes
  `.numerator` and `.denominator`.
- **Durations:** `0.5s`, `250ms`, `7m`, `4m1s`, `1s250ms` (compound units in
  decreasing `m`, `s`, `ms` order).
- **Layout and angles:** `pt`, `px` (`96px == 72pt`), `%`, `deg`. Mismatched
  units fail explicitly.
- **Vectors and matrices:** numeric `List`s support pointwise arithmetic,
  `dot`, `norm`, `cross`, and `concat(a, b)`. Row-major nested lists
  (`List<List<Number, 3>, 2>`) support matrix `*`, `transpose`, and `inverse`
  (up to 64×64).

### Scalar casts and conversions

Function calls try an exact type match first, then allow one supported scalar
cast per argument (for example, passing `"1.5"` to a `Number` parameter). An
invalid string fails with a conversion error.

- A `Duration` converts to exact seconds when passed to a `Number` parameter,
  returned from a `Number` expression, or mixed in arithmetic/comparisons such
  as `2 + 500ms` or `500ms < 1`. Scaling a duration by a number returns a
  `Duration`; dividing two durations returns a unitless ratio.
- A `Number` passed to a `Duration` parameter is interpreted as seconds
  (`wait(0.5)` waits `500ms`).
- Passing a `Number` or `Duration` to a `String` parameter formats it like
  `str(value)` (default duration formatting uses seconds and milliseconds such
  as `"1s500ms"`, or exact fractions like `"1/3s"`). When two clauses require
  the same number of casts, Ebi prefers fewer string conversions.

Explicit constructors and parsers:

- `float(value)` — parses decimal or duration strings and converts durations to
  seconds.
- `int(value)` — parses integer or duration strings, truncates numbers toward
  zero, and converts booleans to `0` or `1`.
- `bool(value)` — converts zero/nonzero numbers and `"false"`/`"true"` strings.
- `Duration(value)` — converts seconds or parses unit-bearing strings such as
  `"1s500ms"`.
- `try_int`, `try_float`, `try_bool`, `try_duration` — return `Option<T>` when
  parsing may fail.
- `str(value, format=...)` — formats any value as text.

## Strings and formatting

Ordinary strings interpolate expressions and Python-style format specifications
without an `f` prefix. Raw `r"..."` strings keep braces literal while retaining
standard escapes (`\n`, `\"`). Double braces write literal braces. Triple
quotes (`"""..."""` / `'''...'''`) preserve multiline text.

```ebi-demo
let num = 42
let binary = "bits={num:08b}"
let fraction = "share={0.125:.1%}"
let literal = r"{this is literal text}"
mut count = 1
sig caption = "count={count}"
count = 2
{binary=binary, fraction=fraction, literal=literal, caption=caption}
```

`str(value, format="08b")` uses the same formatter (`b`, `o`, `x`, `X`, `d`,
`c`, `f`, `F`, `e`, `E`, `g`, `G`, `%`, `conversion="s"|"r"|"a"`, alignment,
fill, sign, and precision; locale `n` is rejected).

String methods operate on Unicode scalar values: `len()` (or `len(text)`),
`trim()`, `split(separator)` (nonempty separator, preserves empty pieces),
`replace(from, to)`, and `pad_start` / `pad_end` / `pad_center(width, fill?)`
(single-character fill, space by default).

## Records, enums, options, and unions

Record types are structural and compose with `&` and `-`:

```ebi
type RunInfo = { run: String, n: Number }
type Measurements = { x: Number, y: Number }
type Sample = RunInfo & Measurements
type Coordinates = Sample - RunInfo
```

- **Enums** support payloads and exhaustive [`match`](syntax.md#match-statements).
- **`Option<T>`** represents an optional value (`Some` / `None`). Use
  `option.unwrap(default)` to extract a value or fall back to a default.
- **String literal unions** define closed sets of choices and can be named with
  `type`:

```ebi-demo
type Variant = "before" | "after"
fn select_variant(variant: Variant): Variant { return variant }
select_variant("before")
```

The standard library provides `Easing` and `EditAnimation`, and you can define
narrower aliases such as `type AnimationType = "type" | "morph"`.

## Random values

`Random(seed=42)` creates a deterministic random source (seed defaults to `0`).
Seeds and sample indices are nonnegative 64-bit integers. Each method takes an
explicit sample index, so sampling in any order yields identical results:

```ebi-demo
let rng = Random(seed = 42)
let x = rng.number(0, min = -40%, max = 40%)
let count = rng.integer(1, min = 1, max = 5)
let visible = rng.chance(2, probability = 0.75)
let direction = rng.choose(3, [-1, 1])
{x=x, count=count, visible=visible, direction=direction}
```

`number` and `integer` include `min` and exclude `max`. Without bounds,
`number` samples `[0, 1)`; pass matching unit bounds to sample percentages,
durations, or angles directly. `integer` requires both bounds, `chance` takes a
probability in `[0, 1]`, and `choose` picks one item from a nonempty list or
array.
