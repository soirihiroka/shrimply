# Quickstart

```ebi-demo-open
let sans = Font(["Noto Sans JP", "sans-serif"])
let title = <Text font={sans} font_size={72pt} font_weight={650} fill="light1">Hello World</Text>

let blue_start = [-47%, 76%]
let orange_start = [54%, 82%]
let violet_start = [-29%, 101%]
let green_start = [32%, 72%]
let blue = <Box position={blue_start} w-126 h-126 rounded-full fill="blue2" x_align={Align.Center} y_align={Align.Center}/>
let orange = <Box position={orange_start} w-150 h-84 rounded-2 fill="orange2" rotation={-24deg} x_align={Align.Center} y_align={Align.Center}/>
let violet = <Box position={violet_start} w-114 h-66 rounded-2 fill="purple2" rotation={24deg} x_align={Align.Center} y_align={Align.Center}/>
let green = <Box position={green_start} w-96 h-96 rounded-full fill="green2" x_align={Align.Center} y_align={Align.Center}/>
# Show the shapes before the title so they stay behind it.
blue
orange
violet
green

title.write(duration = 800ms)
wait(550ms)
title.edit("Hello Ebi!", animation = "typewriter", duration = 550ms)

let fonts = [
    Font(["Lobster", "sans-serif"]),
    Font(["Playfair Display", "serif"]),
    Font(["Bricolage Grotesque", "sans-serif"]),
    Font(["Rubik", "sans-serif"])
]
wait(100ms)
for font in fonts {
    title.edit("Hello Ebi!", font = font, duration = 0s)
    wait(100ms)
}
title.edit("Hello Ebi!", font = sans, duration = 0s)
wait(80ms)

fn toss(start: List<Percent, 2>, end_x: Percent, apex: Percent, flight: Duration, launch: Number): Curve<List<Percent, 2>> {
    let bottom = 84%
    # Short time handles leave more of the flight near the apex.
    let handle_fraction = 1 / 16
    let distance = end_x - start[0]
    let handle_time = flight * handle_fraction
    return Curve(keys = [
            Keyframe(time = 0s, value = start, tangents = "manual",
                handle_out = {
                    time = handle_time,
                    value = [distance * launch, (apex - start[1]) * 4 / 3]
                }),
            Keyframe(time = flight, value = [end_x, bottom], tangents = "manual",
                handle_in = {
                    time = -handle_time,
                    value = [-distance / 8, (apex - bottom) * 4 / 3]
                })
        ])
}

<Animation duration={1030ms}>
    {blue.move_to(toss(blue_start, 37%, -25%, 720ms, 0.20))}
    <Animation offset={80ms}>
        {orange.move_to(toss(orange_start, -31%, -32%, 810ms, 0.39))}
        {orange.rotate_to(78deg, duration = 810ms, ease = "linear")}
    </Animation>
    <Animation offset={160ms}>
        {violet.move_to(toss(violet_start, 35%, -11%, 870ms, 0.11))}
        {violet.rotate_to(-52deg, duration = 870ms, ease = "linear")}
    </Animation>
    <Animation offset={240ms}>
        {green.move_to(toss(green_start, -43%, -19%, 770ms, 0.32))}
    </Animation>
</Animation>
wait(290ms)
title.uncreate(duration = 700ms)
wait(200ms)
```

Edit the opening greeting or try a different font in the preview. Save the source as `hello.ebi` and drag it onto a Shrimply video track, or render it from the terminal.

```console
$ shrimply ebi check hello.ebi
$ shrimply ebi video hello.ebi --output hello.mp4
```

To set the opening greeting from Shrimply's inspector, replace `Hello World` in the `Text` with `{reflect("Hello World", label="Title")}`.

Next, learn [expressions and types](language.md) or browse the [components](components.md).
