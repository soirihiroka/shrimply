# GPU shaders

```ebi-demo-open
fn<sig> rings(ctx: ShaderContext, sig phase: Number, shadow: Color, tint: Color): Color {
    let aspect = ctx.resolution[0] / ctx.resolution[1]
    let x = aspect * (2 * ctx.u - 1) - 0.26 * cos(phase)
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
    let aspect = ctx.resolution[0] / ctx.resolution[1]
    let x = aspect * (2 * ctx.u - 1)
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
mut ripple_width = 44%
let panel_size = [1024, 768]
let ripple_shader = rings(phase = phase, shadow = Color("dark4"), tint = Color("blue1"))
let plasma_shader = plasma(phase = phase)

let panels = <Box width={100%} height={100%} p-14 gap-10 flex flex-row fill="#11141D">
    <Box width={ripple_width} height={100%} p-8 rounded-lg fill="#202638">
        <Image width={100%} height={100%} fit="cover" rounded src={ShaderTexture(
            size = panel_size,
            shader = ripple_shader,
        )}/>
    </Box>
    <Box width={96% - ripple_width} height={100%} p-8 rounded-lg fill="#302331">
        <Image width={100%} height={100%} fit="cover" rounded src={ShaderTexture(
            size = panel_size,
            shader = plasma_shader,
        )}/>
    </Box>
</Box>

<Animation>
    {panels}
    {animate(progress, to = 1, duration = 6s, ease = "linear")}
    <Animation flow="sequence">
        {animate(ripple_width, to = 64%, duration = 3s, ease = "smootherstep")}
        {animate(ripple_width, to = 44%, duration = 3s, ease = "smootherstep")}
    </Animation>
</Animation>
```

## Animate shader inputs

`ShaderTexture` runs a function from `ShaderContext` to `Color` once per texel.
The shader takes `ctx: ShaderContext`. Read `ctx.u` and `ctx.v` for the
normalized texel-center coordinates, measured from the top-left. They are
also available as `ctx.uv[0]` and `ctx.uv[1]`. `ctx.resolution` holds the
texture width and height in pixels, and `ctx.dpi` holds the Ebi viewport DPI.

A named partial call such as `plasma(phase = phase)` checks `phase` against
the declared parameter and returns a function whose remaining parameter
is `ShaderContext`. Bind each extra parameter before passing the function
to `ShaderTexture`.

In the demo, `animate` drives the mutable `progress` binding, and both
`fn<sig>` shaders bind the derived `phase` signal through a `sig` parameter.
The rings also bind two Adwaita colors as constants. Ebi samples the signal at the current timeline position and sends the
value to the GPU. The animated `Image.src` uses the GPU texture directly.

The demo renders each texture at 1024 × 768. Both images use `fit="cover"`
to fill their frames with a centered crop as the panel widths change.

Shader inputs support unitless `Number`, `Bool`, `Color`, and fixed-size
numeric lists. Shader bodies support arithmetic, comparisons, `let`,
`if`, `return`, constant list indices, `Rgb`, literal `Color`, RGB channel
reads, and direct calls to supported math functions and pure helpers. GPU
computations use 32-bit floats. Return normalized finite color channels.

## Export WGSL

`shader_wgsl(shader = ripple_shader)` returns the generated compute source without
starting a GPU pass. A WebGPU host can bind an RGBA8 storage texture at group
0 binding 0 and dispatch over its dimensions in 8×8 workgroups. Binding 1 is a read-only buffer
of packed 32-bit floats. Start with the DPI, followed by the bound arguments
at the offsets named in the generated source. Boolean values use 0 or 1 and
colors use straight sRGBA channels.
