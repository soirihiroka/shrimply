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
[GPU functions](#gpu-functions).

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
(such as `Duration <= 1s`). Clause domains must be provably disjoint—overlapping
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

## GPU functions

An Ebi function that takes `ctx: ShaderContext` and returns a `Color` can run
on the GPU per texel through `ShaderTexture` or `Material.shader`. Use
[partial application](#partial-application) to bind uniforms and live `sig`
parameters by name:

```ebi-demo-open
fn<sig> rings(ctx: ShaderContext, sig phase: Number, shadow: Color, tint: Color): Color {
    let x = ctx.aspect * (2 * ctx.u - 1) - 0.26 * cos(phase)
    let y = 2 * ctx.v - 1 - 0.26 * sin(phase)
    let distance = hypot(x, y)
    let wave = 0.5 + 0.5 * cos(20 * distance - 3 * phase)
    let glow = wave * wave / (1 + 1.15 * distance * distance)
    return Rgb(
        lerp(shadow.to_rgb().red, tint.to_rgb().red, glow),
        lerp(shadow.to_rgb().green, tint.to_rgb().green, glow),
        lerp(shadow.to_rgb().blue, tint.to_rgb().blue, glow),
    )
}

fn<sig> plasma(ctx: ShaderContext, sig phase: Number): Color {
    let x = ctx.aspect * (2 * ctx.u - 1)
    let y = 2 * ctx.v - 1
    let flow_x = x + 0.38 * sin(2 * y + 0.95 * cos(3 * x + phase))
    let flow_y = y + 0.33 * cos(2.4 * x - 0.95 * sin(3 * y - phase))
    let current = sin(3.8 * flow_x + 2.6 * flow_y + 1.4 * sin(2.7 * flow_y - phase))
    let shear = cos(1.7 * flow_x - 4.6 * flow_y + 1.2 * sin(2.1 * flow_x + phase))
    let seam = sin(4.5 * flow_y + 2.4 * flow_x + 1.6 * current)
    let glow = 0.5 + 0.24 * current + 0.18 * shear + 0.08 * seam
    let rim = 1 - abs(seam)
    let hue = TAU * (0.56 + 0.89 * glow - 0.21 * shear)
    let highlight = glow * glow * (0.6 * glow + 0.18 * rim * rim)
    let chroma = 0.5 * glow * (1 - highlight)
    return Rgb(
        highlight + chroma * (1 + cos(hue)),
        highlight + chroma * (1 + cos(hue - TAU / 3)),
        highlight + chroma * (1 + cos(hue + TAU / 3)),
    )
}

mut progress = 0
sig phase = TAU * progress
let ripple_shader = rings(phase = phase, shadow = Color("dark4"), tint = Color("blue1"))
let plasma_shader = plasma(phase = phase)

<Box w-full h-full p-14 gap-10 flex-row fill="#11141D">
    <Box flex-1 h-full p-8 rounded-lg fill="#202638">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader = ripple_shader)}/>
    </Box>
    <Box flex-1 h-full p-8 rounded-lg fill="#302331">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader = plasma_shader)}/>
    </Box>
</Box>
animate(progress, to = 1, duration = 6s, ease = "linear")
```

### `ShaderContext` and supported subset

- `ctx.u`, `ctx.v`, and `ctx.uv` give normalized coordinates from the top-left.
- `ctx.resolution` gives the texture size in pixels, `ctx.aspect` is width
  divided by height, and `ctx.dpi` gives the viewport DPI.
- Bound arguments stay type-checked; bound `sig` parameters are sampled every
  frame and update the GPU texture automatically.
- Omit `size` on `ShaderTexture` to match the `Image` frame's pixel dimensions,
  or pass `size` for a fixed-resolution [Texture](types/textures.md).
- Supported bound input types: unitless `Number`, `Bool`, `Color`, and
  fixed-size numeric lists.
- Supported body constructs: arithmetic, comparisons, `let`, `if`, `return`,
  constant list indexing, `Rgb`, literal `Color`, RGB channel reads, supported
  math functions, and direct calls to pure helpers. GPU evaluation uses 32-bit
  floats; return normalized finite color channels.

### Math on the CPU and GPU

Ordinary Ebi code and texture, material, vertex, and fragment shaders share
scalar and vector operations. Scalar operations include `fract`, `lerp`,
`smoothstep`, `clamp`, and trigonometry. Vector operations include `dot`,
`norm`, `normalize`, and `cross`. Use fixed-length lists of two to four
numbers for shader vectors and three numbers for `cross`. Normalizing a zero
vector returns zero.

Both gradient noise functions take a two-element `List<Number, 2>` and return
`[value, dx, dy]`, where `dx` and `dy` are the analytic partial derivatives
with respect to the input coordinates. Use them in ordinary Ebi code and in mesh
vertex and fragment shaders.

| Function | Lattice and interpolation |
| --- | --- |
| `perlin_noise([x, y])` | Improved Perlin noise with quintic interpolation on a square lattice. |
| `simplex_noise([x, y])` | Simplex gradient noise with radial falloff on a triangular lattice. |

### Export WGSL

`shader_wgsl(shader = ripple_shader)` returns the generated WGSL compute source
without running a GPU pass. A WebGPU host binds an RGBA8 storage texture at
group 0 binding 0 and dispatches in 8×8 workgroups. Binding 1 is a read-only
packed 32-bit float buffer starting with DPI followed by the bound arguments at
the offsets named in the generated source (`Bool` uses 0/1; `Color` uses
straight sRGBA channels).
