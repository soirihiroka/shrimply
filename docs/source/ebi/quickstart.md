# Quickstart

```ebi-demo-open
<Box w-full h-full flex-row items-center justify-center fill="#151C2D" overflow="hidden">
    <Box width={120%} h-136 shrink-0 flex-col gap-8 rotation={-12deg}>
        <Box w-full h-30 fill="#263954"/>
        <Box w-full h-4 fill="#394C6D"/>
        <Box w-full h-32 fill="#202F47"/>
        <Box w-full h-4 fill="#2D4161"/>
        <Box w-full h-26 fill="#22324B"/>
    </Box>
</Box>

let sans = Font(["Noto Sans JP", "sans-serif"])
let title = <Text font={sans} font_size={72pt} font_weight={650} fill="light1">Hello World</Text>

let seed = 51

fn launch_position(rng: Random): List<Percent, 2> {
    let side = rng.choose(0, [-1, 1])
    let x = rng.integer(1, min = 30, max = 55) * 1%
    let offscreen_y = 120%
    return [side * x, offscreen_y]
}

let blue_rng = Random(seed)
let orange_rng = Random(seed + 1)
let violet_rng = Random(seed + 2)
let green_rng = Random(seed + 3)
let blue_start = launch_position(blue_rng)
let orange_start = launch_position(orange_rng)
let violet_start = launch_position(violet_rng)
let green_start = launch_position(green_rng)

let glass = Material.glass(blur = 7pt, refraction = 16pt, tint = Color("#9BCEFF32"))
let paper = Material.paper(color = Color("#CCACDE"), grain = 0.85, scale = 1.2)
let hatches = Material.hatches(
    color = Color("#214E418C"), density = 38, angle = 38deg, width = 1pt, crosshatch = true,
)
let rest_radius = 40pt
mut tonal_radius = rest_radius
let blue = <Box position={blue_start} w-126 h-126 rounded-32 corner_style="continuous" material={glass}
    x_align={Align.Center} y_align={Align.Center}/>
let orange = <Box position={orange_start} w-150 h-84 radius={tonal_radius}
    fill="#F5C3A8" rotation={-24deg} x_align={Align.Center} y_align={Align.Center}/>
let violet = <Box position={violet_start} w-114 h-66 rounded-2 material={paper}
    rotation={24deg} x_align={Align.Center} y_align={Align.Center}/>
let green = <Box position={green_start} w-96 h-96 rounded-full fill="#78D5A5" material={hatches}
    x_align={Align.Center} y_align={Align.Center}/>
# Place the shapes behind the title and keep them hidden until they launch.
let shapes = [blue, orange, violet, green]
shapes.fade_out(duration = 0s)

title.write(duration = 800ms)
wait(550ms)
title.edit("Hello Ebi!", animation = "type", duration = 550ms)

let fonts = [
    Font(["Lobster", "sans-serif"]),
    Font(["Playfair Display", "serif"]),
    Font(["Bricolage Grotesque", "sans-serif"]),
    Font(["Rubik", "sans-serif"])
]
wait(100ms)
for font in fonts {
    title.edit(font = font)
    wait(100ms)
}
title.edit(font = sans)
wait(80ms)

let longest_flight = 880ms
let stagger = 80ms

fn toss(shape: Element, start: List<Percent, 2>, rng: Random, delay: Duration): Animation {
    let flight = rng.integer(3, min = 720, max = longest_flight / 1ms) * 1ms
    let end_x = -start[0] * rng.integer(4, min = 7, max = 11) / 10
    let apex = rng.number(5, min = -32%, max = -15%)
    let turn = rng.number(6, min = -100deg, max = 100deg)
    # Short time handles leave more of the flight near the apex.
    let distance = end_x - start[0]
    let handle_time = flight / 16
    let lift = (apex - start[1]) * 4 / 3
    let path = Curve(keys = [
        Keyframe(time = 0s, value = start, tangents = "manual",
            handle_out = {
                time = handle_time,
                value = [distance / 4, lift]
            }),
        Keyframe(time = flight, value = [end_x, start[1]], tangents = "manual",
            handle_in = {
                time = -handle_time,
                value = [-distance / 8, lift]
            })
    ])
    return <Animation offset={delay}>
        {shape.fade_in(duration = 0s)}
        {shape.move_to(path)}
        {shape.rotate_to(turn, duration = flight, ease = "linear")}
        <Animation offset={flight}>
            {shape.fade_out(duration = 0s)}
        </Animation>
    </Animation>
}

<Animation duration={longest_flight + 3 * stagger}>
    {toss(blue, blue_start, blue_rng, 0ms)}
    {toss(orange, orange_start, orange_rng, stagger)}
    {toss(violet, violet_start, violet_rng, 2 * stagger)}
    {toss(green, green_start, green_rng, 3 * stagger)}
    <Animation offset={stagger} flow="sequence">
        {animate(tonal_radius, to = 12pt, duration = 230ms)}
        {animate(tonal_radius, to = rest_radius, duration = 430ms)}
    </Animation>
</Animation>
wait(290ms)
title.uncreate(duration = 700ms)
wait(200ms)
```

Change the text in `title.edit("Hello Ebi!", ...)` to try a different greeting. The later font edits keep that text. Save the source as `hello.ebi` and drag it onto a Shrimply video track, or render it from the terminal.

Change `seed` to try different tosses. The [random source](functions.md#random-values) gives each shape repeatable directions, heights, and spins.

The blue shape uses `Material.glass` to blur and bend the stripes behind it.
The peach shape animates its corner radius over a tonal fill, inspired by
Material 3 Expressive. The violet shape uses `Material.paper` for fine
fibers, and the green circle uses `Material.hatches` for overlapping ink
strokes. [Surface controls and more examples](layout.md#surface-materials)

```console
$ shrimply ebi check hello.ebi
$ shrimply ebi video hello.ebi --output hello.mp4
```

To set the opening greeting from Shrimply's inspector, replace `Hello World` in the `Text` with `{reflect("Hello World", label="Title")}`.
