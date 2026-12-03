# CodeView

```ebi-demo-open
let before = r"def label(count):\n    return f'Items: {count}'"
let after = r"def label(count):\n    return f'{count:02} items'"
let view = <CodeView code={before} lang="python" w-340 h-144 font_size={16pt}
    line_numbers={true} x_align={Align.Center} y_align={Align.Center}/>
view.range(line=2).select(duration=300ms)
wait(400ms)
view.range(line=1, end_line=2).edit(code=after, duration=700ms, animation="typewriter")
wait(500ms)
view.range(line=1, end_line=2).edit(code=before, duration=700ms, animation="typewriter")
view.select(duration=200ms)
```

Edit either string, or try `animation="morph"` to move the surviving code into place. CodeView displays the source without running it.

Use `src="file.py"`, `code={source}`, or a literal XML body. Give inline source a `lang`. Fixed dimensions let you [scroll](scrolling.md) or [wrap long lines](text-wrapping.md).

A `CodeView` defaults to monospace. `Text` defaults to sans-serif.

## Patch and edit

`CodeStyle`, `CodeTheme` and `CodeSpan` name the records returned by their
same-named constructors. `Text.edit` and `CodeView.edit` default to `0s`.
Other timed methods default to `300ms`. Set `ease` to change the pacing of a
timed edit. It defaults to `"spring"`.

```ebi-signature
view.edit(text?: String, font?: Font, animation: String = "morph"): Animation
code.patch(src: String, animation: String = "morph", file?: String, range?: CodeRange): Animation
selection.edit(code?: String, src?: String, animation: String = "morph", file?: String): Animation
```

Use `edit(text, font=...)` on a `Text` or `CodeView` to replace its
content on the timeline. Use `edit(font=...)` to change the font and keep the
current text. For text driven by a signal, bind the font to a signal to change
it over time. A `CodeView` highlights the replacement in its current
language. Use `selection.edit(code=...)` to change only a source range. Pass a
patch or replacement file as `src`. Specify `file` when the diff contains
changes for multiple files.

* `morph` moves surviving text; only inserted/removed text fades.
* `fade` crossfades the old/new source.
* `typewriter` backspaces removed text, then types inserted text.

## Select a range

```ebi-signature
code.range(name?: String, level?: Number, line?: Number, end_line?: Number,
           column?: Number, character?: Number, length?: Number,
           regex?: String, occurrence?: Number, within?: CodeRange): CodeRange
code.ranges(name?: String, level?: Number, line?: Number, end_line?: Number,
            column?: Number, character?: Number, length?: Number,
            regex?: String, within?: CodeRange): List<CodeRange>
```

`range` needs a selector and a unique match. `ranges` returns all matches,
possibly empty; `occurrence` is only available on `range`.

| Selector | Meaning |
| --- | --- |
| `name="WorkQueue.push"` | Qualified declaration name; a unique bare name also works. |
| `level=2` | Syntax depth. |
| `line=24, end_line=28` | Source line interval. |
| `line=24, column=8, length=5` | Text within a source line. |
| `character=120, length=8` | Text at a global character offset. |
| `regex="return [0-9]+", occurrence=2` | A regex match; use raw strings for regex braces. |
| `within=code.range(name="WorkQueue")` | Restrict another selector to this interval. |

Lines, columns, characters and occurrences start at 1. The `end_line` selector
includes that line; returned `CodeRange` endpoints are exclusive.
Bound ranges belong to one view/revision. Query again after a patch; inline
chains resolve when their animation is placed.

## Fold and style

```ebi-signature
selection.fold(): Animation
selection.unfold(): Animation
selection.select(): Animation
selection.scroll_to(align: String = "nearest"): Animation
selection.style(style: CodeStyle): Animation
code.select(ranges?: List<CodeRange>): Animation
code.style(spans?: List<CodeSpan>, theme?: CodeTheme,
           line_numbers?: Bool, scope_indicators?: Bool): Animation
```

Folds affect one scope independently. A line/regex selection chooses its
innermost containing scope; unrelated scopes cannot be folded together.

`CodeStyle` accepts fill, background, opacity, bold, italic, underline and
strike; `CodeTheme` applies named capture rules, and `CodeSpan` overrides
explicit source ranges. Later spans win. `code.select()` clears selection;
`code.style(spans=[])` clears span overrides.

Line numbers and scope indicators default to hidden. Animate them with
`code.style(line_numbers=true, scope_indicators=true)`. Scope chevrons rotate
with folding. A signal-owned property must be changed through its input,
instead of a second style/patch writer.

Bundled languages: Ebi, Python, Rust, JavaScript, TypeScript, TSX, C/C++, JSON,
Bash, TOML, YAML, SQL and plain text. Invalid displayed code remains visible
with syntax diagnostics.
