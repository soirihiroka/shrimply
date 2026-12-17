# Text

`Text` renders styled, multi-line typography that participates in
[Box layout](../layout.md) and supports animated content edits, font swaps, and
visible carets.

```ebi-demo-open
let sample = """
First   line.
Second line with several words.
AnExtraordinarilyLongWord
""".trim()

mut mode: "normal" | "pre-wrap" | "nowrap" | "pre-line" = "normal"
mut breaking: "normal" | "anywhere" = "normal"
mut panel_width = 300pt
let heading = <Text font_size={20pt} fill="blue2" position={[0pt,-90pt]}>{mode} · {breaking}</Text>
let panel = <Box width={panel_width} height={145pt} p-16 rounded-lg bg-card_bg_dark
    white_space={mode} overflow_wrap={breaking} overflow-x-hidden
    x_align={Align.Center} y_align={Align.Center}>
    <Text font_size={18pt} text={sample} />
</Box>
panel
heading

let resize = <Animation flow="sequence">
    {animate(panel_width, to=185pt, duration=1.4s, ease="smootherstep")}
    {animate(panel_width, to=300pt, duration=1.4s, ease="smootherstep")}
</Animation>

<Animation>
    {resize.repeat(3)}
    <Animation flow="sequence">
        {wait(800ms)}
        {animate(mode, to="pre-wrap", duration=0s)}
        {wait(1.6s)}
        {animate(breaking, to="anywhere", duration=0s)}
        {wait(1.2s)}
        {animate(mode, to="nowrap", duration=0s)}
        {wait(1.3s)}
        {animate(mode, to="pre-line", duration=0s)}
        {wait(1.5s)}
        {animate(mode, to="normal", duration=0s)}
        {animate(breaking, to="normal", duration=0s)}
    </Animation>
</Animation>
```


## Wrapping and whitespace

`Text` defaults to `whitespace-normal` (whereas [Code](../code.md) defaults to
`whitespace-pre`). Apply a utility directly to `Text` or inherit it from an
enclosing `Box`, or bind `white_space={mode}` to switch dynamically:

| Utility | Spaces and tabs | Explicit line breaks | Wraps at box edge |
| --- | --- | --- | --- |
| `whitespace-normal` | Collapse | Collapse | Yes |
| `whitespace-pre-wrap` | Keep | Keep | Yes |
| `whitespace-pre-line` | Collapse | Keep | Yes |
| `whitespace-nowrap` | Collapse | Collapse | No |
| `whitespace-pre` | Keep | Keep | No |

Add `wrap-anywhere` or `wrap-break-word` (`overflow_wrap`) to break long tokens
that exceed a fixed width, and `overflow-x-hidden` to clip horizontal overflow.

## Fonts and weights

- `Font(["Bricolage Grotesque", "sans-serif"])` specifies an
  ordered fallback stack of installed, bundled, or remote Google Fonts, or a
  relative font file path. `Text` defaults to `Font(["sans-serif"])`;
  [Code](../code.md) defaults to `Font(["monospace"])`.
- Set `font_size={24pt}` (or `text-sm`, `text-base`,
  `text-lg`, `text-xl`, `title`) and `font_weight={650}` (`1` to `1000`,
  default `400`; variable fonts interpolate intermediate weights smoothly).
- Set `fill="light1"`, `text-blue2`, or a
  [linear gradient](../graphics.md#linear-gradients).

## Text editing and cursors

Use `.edit(...)` to replace a `Text` element's string or `Font` on the timeline,
and attach `TextCursor` values to display one or more 1-based `(row, column)`
carets:

```ebi-demo-open
let line = <Text font_size={28pt} font_weight={650} fill="light1"
    x_align={Align.Center} y_align={Align.Center}>Draft cut</Text>
line
wait(450ms)
line.edit("Draft timeline", animation="type", duration=650ms)
wait(450ms)
line.edit("Final timeline", animation="morph", duration=650ms)
wait(500ms)
```

```ebi-signature
text.edit(
    text?: String,
    font?: Font,
    animation: "morph" | "type" = "morph",
    duration: Duration = 0s,
    ease: Easing = "spring"
): Animation

TextCursor(
    row: Number,
    column: Number,
    shape: "bar" | "block" = "bar",
    color?: Color,
    width?: Length,
    radius?: Length
): TextCursor
```

- `"type"` preserves the shared prefix, backspaces to the first difference, and
  types the new characters.
- `"morph"` translates surviving characters into their new positions while
  fading added and removed characters.
- Call `line.edit(font=new_font)` without `text` to swap fonts in place (or bind
  `font={sig_font}` when text itself is driven by a signal).
- Pass `cursors=[TextCursor(1, 1, shape="block", color=Color("#62a0ea66"))]` on
  either `Text` or [Code](../code.md) (`"bar"` marks an insertion point;
  `"block"` covers the character cell).
