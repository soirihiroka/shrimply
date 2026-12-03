# GPU shaders

```ebi-demo-open
fn rings(u: Number, v: Number, phase: Number): Color {
    let x = 2 * u - 1 - 0.26 * cos(phase)
    let y = 2 * v - 1 - 0.26 * sin(phase)
    let distance = hypot(x, y)
    let wave = 0.5 + 0.5 * sin(34 * distance - 3 * phase)
    let light = wave * wave / (1 + 1.8 * distance * distance)
    return Rgb(0.025 + 0.25 * light, 0.08 + 0.82 * light, 0.17 + 0.79 * light)
}

fn plasma(u: Number, v: Number, phase: Number): Color {
    let x = 2 * u - 1
    let y = 2 * v - 1
    let folds = sin(12 * x + 2 * sin(6 * y + phase))
    let waves = sin(8 * y - 2 * phase + 2 * sin(5 * x - phase))
    let glow = 0.5 + 0.25 * (folds + waves)
    let edge = 1 - abs(folds * waves)
    return Rgb(0.08 + 0.86 * glow, 0.03 + 0.42 * glow * edge, 0.06 + 0.24 * edge * (1 - glow))
}

mut phase = 0
mut ripple_width = 44%
let panel_size = [256, 192]

let panels = <Box width={100%} height={100%} p-14 gap-10 flex flex-row fill="#11141D">
    <Box width={ripple_width} height={100%} p-8 rounded-lg fill="#202638">
        <Image width={100%} height={100%} rounded src={ShaderTexture(
            size = panel_size,
            shader = rings,
            inputs = { phase = phase },
        )}/>
    </Box>
    <Box width={96% - ripple_width} height={100%} p-8 rounded-lg fill="#302331">
        <Image width={100%} height={100%} rounded src={ShaderTexture(
            size = panel_size,
            shader = plasma,
            inputs = { phase = phase },
        )}/>
    </Box>
</Box>

<Animation>
    {panels}
    {animate(phase, to = TAU, duration = 6s, ease = "linear")}
    <Animation flow="sequence">
        {animate(ripple_width, to = 64%, duration = 3s, ease = "smootherstep")}
        {animate(ripple_width, to = 44%, duration = 3s, ease = "smootherstep")}
    </Animation>
</Animation>
```

The left panel widens as the radial waves and plasma folds animate. Scrub to the middle to see the widest state.

## Animate shader inputs

`ShaderTexture` runs a pure Ebi function once per texel on WebGPU. Its first
two parameters receive the normalized coordinates of the texel center, from
the top-left. Match any remaining parameters by name in the `inputs` record.
The function returns a `Color`, and the pass produces an ordinary RGBA8
`Texture`.

Ebi samples signals in the `inputs` record at the requested timeline position
and sends the current values to the GPU. A constant input record produces a
static texture. Keep the `ShaderTexture` call connected to an animated
property such as `Image.src` to update it during playback.

The example animates the left `Box` width independently of each shader's
fixed texture resolution. The right panel uses the remaining width, with
space reserved for the gap.

Shader inputs support unitless `Number`, `Bool`, `Color`, and fixed-size
numeric lists. Shader bodies support arithmetic, comparisons, `let`,
`if`, `return`, constant list indices, `Rgb`, literal `Color`, RGB channel
reads, and direct calls to supported math functions and pure helpers. GPU
computations use 32-bit floats. Return normalized finite color channels.

## Export WGSL

`shader_wgsl(shader = rings)` returns the generated compute source without
starting a GPU pass. A WebGPU host can bind an RGBA8 storage texture at group
0 binding 0 and dispatch over its dimensions in 8×8 workgroups. When the
function takes inputs, binding 1 is a read-only buffer of packed 32-bit
floats. The generated source lists the offsets by name. Boolean values use
0 or 1 and colors use straight sRGBA channels.
