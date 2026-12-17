# Code

```ebi-demo-open
type PreviewEdit = "type" | "morph"
let effect: PreviewEdit = "type"
let pattern = r"0[0-9]"
let replacement = "04"
mut row = 1
mut column = 1
mut cursor_shape: "block" | "bar" = "block"
sig cursors: List<TextCursor> = [TextCursor(row, column, shape=cursor_shape)]
fn highlight(radius: Length): CodeTheme {
    return CodeTheme(selection=Color("#3584e470"), inactive_opacity=0.65, selection_radius=radius)
}

let view = <Code lang="python" width={84%} h-134 font_size={13pt} line_height={18pt}
    theme={highlight(0pt)} cursors={cursors} line_numbers={true} scope_indicators={true}
    position={[0pt, -14pt]} x_align={Align.Center} y_align={Align.Center}>
    def summarize(items):
        total = sum(items)
        return f"{total:02}"

    def report(items):
        label = summarize(items)
        return f"Total: {label}"
</Code>
let command_hint = <Text font={Font(["monospace"])} font_size={14pt} fill="blue2"
    position={[0pt, 81pt]} x_align={Align.Center} y_align={Align.Center}>NORMAL</Text>
view
command_hint
wait(450ms)
command_hint.edit("3Gf0v")
row = 3
column = 21
view.range(regex="0", within=view.range(name="summarize")).select(duration=250ms, ease="smooth")
wait(350ms)
command_hint.edit("l")
column = 22
view.range(regex=pattern).select(duration=250ms, ease="smooth")
view.style(theme=highlight(2pt), duration=500ms, ease="smooth")
wait(400ms)
command_hint.edit("<Esc>")
view.select(duration=200ms)
command_hint.edit(":%s/" + pattern + "/" + replacement + "/")
view.range(regex=pattern).select(duration=250ms, ease="smooth")
wait(650ms)
cursor_shape = "bar"
view.range(regex=pattern).edit(code=replacement, duration=750ms, animation=effect)
wait(400ms)
cursor_shape = "block"
command_hint.edit("ggzc")
row = 1
column = 1
view.range(name="summarize").fold(duration=150ms, ease="smooth")
wait(650ms)
command_hint.edit("zo")
view.range(name="summarize").unfold(duration=150ms, ease="smooth")
wait(900ms)
```


Passez du code en ligne comme corps XML littéral ou via `code={source}` avec `lang="..."`, ou chargez un fichier relatif à la scène avec `src="file.py"`. Des dimensions fixes permettent de [faire défiler](layout.md#overflow-and-scrolling) ou de [passer les longues lignes à la ligne](layout/text.md#wrapping-and-whitespace) ; consultez [Texte et polices](layout/text.md#text-editing-and-cursors) pour les options de `TextCursor`.

Langages inclus : Ebi, Python, Rust, JavaScript, TypeScript, TSX, C/C++, JSON, Bash, TOML, YAML, SQL et texte brut.

## Correctifs et modifications

```ebi-signature
code.edit(text?: String, font?: Font, animation: "morph" | "type" = "morph"): Animation
code.patch(patch?: String, src?: String, animation: "morph" | "type" = "morph",
           file?: String, range?: CodeRange): Animation
selection.edit(code?: String, src?: String, animation: "morph" | "type" = "morph",
               file?: String): Animation
```

- Remplacez tout le bloc (`code.edit`), une plage sélectionnée (`selection.edit`), ou appliquez un diff unifié (`code.patch`, en passant `src="..."` pour lire depuis le disque et `file="..."` pour les diffs multi-fichiers).
- `"type"` efface jusqu’à la première différence puis saisit le remplacement ; `"morph"` déplace les jetons conservés et effectue un fondu enchaîné pour le texte ajouté ou supprimé.
- `edit` a une durée par défaut de `0s` ; `patch` a une durée par défaut de `300ms` avec `ease="spring"`.

## Sélectionner une plage

```ebi-signature
code.range(name?: String, level?: Number, line?: Number, end_line?: Number,
           column?: Number, character?: Number, length?: Number,
           regex?: String, occurrence?: Number, within?: CodeRange): CodeRange
code.ranges(name?: String, level?: Number, line?: Number, end_line?: Number,
            column?: Number, character?: Number, length?: Number,
            regex?: String, within?: CodeRange): List<CodeRange>
```

`range` exige une correspondance unique (`occurrence` lève l’ambiguïté) ; `ranges` retourne toutes les correspondances. Les lignes, colonnes, caractères et occurrences sont indexés à partir de 1 (`end_line` est inclus). Interrogez à nouveau les plages après l’application d’un `patch`.

| Sélecteur | Correspondances |
| --- | --- |
| `name="WorkQueue.push"` | Déclaration par nom qualifié ou nom simple unique. |
| `level=2` | Profondeur dans l’arbre syntaxique. |
| `line=24, end_line=28` | Intervalle de lignes inclusif. |
| `line=24, column=8, length=5` | Segment au sein d’une ligne. |
| `character=120, length=8` | Décalage global en caractères et longueur. |
| `regex=r"return [0-9]+", occurrence=2` | Correspondance d’expression régulière. |
| `within=code.range(name="WorkQueue")` | Restreint un autre sélecteur à une plage englobante. |

## Pliage et style

```ebi-demo-open
let alternate: "fade" | "morph" = "fade"
let view = <Code lang="python" width={86%} h-114 font_size={12pt}
    line_numbers={true} scope_indicators={true}
    x_align={Align.Center} y_align={Align.Center}>
    def total(x, y):
        result = x + y
        return result

    print(total(2, 3))
</Code>
let scope = view.range(name="total")
view
wait(500ms)
scope.fold(duration=300ms, ease="linear")
wait(400ms)
scope.unfold(duration=300ms, ease="linear")
wait(500ms)
scope.fold(animation=alternate, duration=300ms, ease="linear")
wait(400ms)
scope.unfold(animation=alternate, duration=300ms, ease="linear")
wait(500ms)
```

```ebi-signature
selection.fold(animation: "collapse" | "morph" | "fade" = "collapse"): Animation
selection.unfold(animation: "expand" | "morph" | "fade" = "expand"): Animation
selection.select(): Animation
selection.scroll_to(align: "nearest" | "start" | "center" | "end" = "nearest"): Animation
selection.style(style: CodeStyle): Animation
code.select(ranges?: List<CodeRange>): Animation
code.style(spans?: List<CodeSpan>, theme?: CodeTheme,
           line_numbers?: Bool, scope_indicators?: Bool): Animation
```

- `fold` et `unfold` ont une durée par défaut de `100ms` (en ciblant la portée la plus interne contenant `selection`).
- `CodeStyle` définit `fill`, `background`, `opacity`, `bold`, `italic`, `underline` et `strike` ; `CodeTheme` configure les règles de capture, la couleur `selection`, `selection_radius` et `inactive_opacity` ; `CodeSpan` remplace des plages explicites.
- `code.select()` efface les mises en évidence ; `code.style(spans=[])` efface les remplacements de plages.
