# Quickstart

Ebi (**Expression-based Interpreter**) is Shrimply's language for procedural
motion graphics and property expressions.

## Your first scene

```ebi-demo-open
let greeting = reflect("Hello, Ebi!", label="Greeting")
mut progress = 0
sig badge_width = 180pt + 120pt * progress

let card = <Box width={badge_width} h-96 rounded-16 bg-blue4
    flex-row items-center justify-center
    x_align={Align.Center} y_align={Align.Center}>
    <Text font_size={32pt} font_weight={650} fill="light1">{greeting}</Text>
</Box>

card.fade_in(duration=400ms)
animate(progress, to=1, duration=700ms, ease="smootherstep")
wait(600ms)
animate(progress, to=0, duration=700ms, ease="smootherstep")
card.fade_out(duration=400ms)
```

Edit **Greeting** in the playground to change the text live.

### What this does

- **`reflect(...)`** exposes a typed input to the playground, Shrimply's
  inspector, and the CLI.
- **`mut` and `sig`** create a mutable animation input (`progress`) and a
  reactive value (`badge_width`) that recalculates automatically as `progress`
  changes.
- **`<Box>` and `<Text>`** declare [elements](elements.md) using XML tag
  syntax.
- **Top-level animation calls** (`fade_in`, `animate`, `wait`, `fade_out`) play
  in sequence along the timeline.

## Run locally or in Shrimply

Save the snippet as `hello.ebi`, then either:

- **In Shrimply:** Drag `hello.ebi` onto a video track. Saving the file reloads
  the clip automatically, and reflected inputs appear in the inspector.
- **From the terminal:** Check or render the scene with the [Ebi CLI](cli.md):

```console
$ shrimply ebi check hello.ebi
$ shrimply ebi video hello.ebi --output hello.mp4
```

## Where to go next

1. [Syntax](syntax.md) — statements, conditionals, `match`, loops, modules, and XML tag calls.
2. [Variables](variables.md) — `let`, `mut`, `sig`, and `reflect(...)` inputs.
3. [Functions](functions.md) — capabilities, partial application, guarded clauses, and GPU functions.
4. [Data Types](types.md) — units, collections, DataFrames, SQL, colors, curves, and textures.
5. [Elements](elements.md) and [Animation](animation.md) — layout, media, charts, 3D scenes, and timeline composition.
