# CodeView

```ebi-demo-open
bg(Color("#151922"))
let before = r"def label(count):\n    return f'Items: {count}'"
let after = r"def label(count):\n    return f'{count:02} items'"
let view = <CodeView code={before} lang="python" w-340 h-144 font_size={16pt}
    line_numbers={true} x_align={Align.Center} y_align={Align.Center}/>
<Animation>{view}</Animation>
view.range(line=2).select(duration=300ms)
wait(400ms)
view.range(line=1, end_line=2).edit(code=after, duration=700ms, animation="typewriter")
wait(500ms)
view.range(line=1, end_line=2).edit(code=before, duration=700ms, animation="typewriter")
view.select(duration=200ms)
```

Edit either string, or try `animation="morph"` to move the surviving code into place. CodeView displays the source without running it.

Use `src="file.py"`, `code={source}`, or a literal XML body. Give inline source a `lang`. Fixed dimensions let you [scroll](scrolling.md) or [wrap long lines](text-wrapping.md).

## Patch and edit

`CodeStyle`, `CodeTheme` and `CodeSpan` name the records returned by their
same-named constructors. Timed methods accept `duration: Duration = 300ms` and `ease: String = "spring"`.

```ebi-signature
code.patch(src: String, animation: String = "morph", file?: String, range?: CodeRange): Animation
selection.edit(code?: String, src?: String, animation: String = "morph", file?: String): Animation
```

Pass a patch file or replacement source file as `src`. Use `edit(code=...)`
for inline replacement text. An edit changes only its selection. Specify
`file` when the diff contains changes for multiple files.

* `morph` moves surviving text; only inserted/removed text fades.
* `fade` crossfades the old/new source.
* `typewriter` backspaces removed text, then types inserted text.

### Regex and Vim-style edits

Both commands animate changes to the displayed source. Use the same
`duration`, `ease`, and `animation` options as for a patch.

```ebi
code.substitute(r"count_([0-9]+)", "total_$1", all=true, duration=500ms)
code.vim("ggVj", duration=300ms)
code.vim("gg0cwtotal<Esc>", animation="typewriter", duration=700ms)
```

`substitute(pattern, replacement, all=false, range?)` replaces the first
regex match in the view or the given range. Set `all=true` for every
non-overlapping match. Line anchors match at individual lines. In replacement
text, use `$1` or `${name}` for captures and `$$` for a literal dollar sign.

`vim(keys, range?)` starts in Normal mode at the start of the view or the
given range. Ending in `v` highlights the character selection. Ending in
`V` highlights whole lines. Ending in Normal or Insert mode clears the previous
highlight. Compose multiple calls to time a highlight and an edit separately.

* Move with `h`, `j`, `k`, `l`, `0`, `^`, `$`, `w`, `b`, `e`,
  `gg`, and `G`. Counts work with repeated motions, and `3G` goes to line 3.
* Insert with `i`, `a`, `I`, `A`, `o`, or `O`. Use `<Esc>` to return
  to Normal mode, `<CR>` for a new line, and `<BS>` to remove the previous
  character. Use `<lt>` for a literal less-than sign before key notation.
* Use `x` to delete a character and `r` to replace one. Use `d` or `c`
  with a motion or in Visual mode. `dd` deletes a line and `cc` changes one.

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
