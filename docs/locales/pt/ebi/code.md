# Código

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


Passe código em linha como corpo XML literal ou `code={source}` com `lang="..."`, ou carregue um arquivo relativo à cena com `src="file.py"`. Dimensões fixas permitem [rolar](layout.md#overflow-and-scrolling) ou [quebrar linhas longas](layout/text.md#wrapping-and-whitespace); consulte [Texto e fontes](layout/text.md#text-editing-and-cursors) para as opções de `TextCursor`.

Linguagens incluídas: Ebi, Python, Rust, JavaScript, TypeScript, TSX, C/C++, JSON, Bash, TOML, YAML, SQL e texto simples.

## Aplicar patches e editar

```ebi-signature
code.edit(text?: String, font?: Font, animation: "morph" | "type" = "morph"): Animation
code.patch(patch?: String, src?: String, animation: "morph" | "type" = "morph",
           file?: String, range?: CodeRange): Animation
selection.edit(code?: String, src?: String, animation: "morph" | "type" = "morph",
               file?: String): Animation
```

- Substitua o bloco inteiro (`code.edit`), um intervalo selecionado (`selection.edit`), ou aplique um diff unificado (`code.patch`, passando `src="..."` para ler do disco e `file="..."` para diffs de vários arquivos).
- `"type"` apaga com backspace até a primeira diferença e digita a substituição; `"morph"` move os tokens sobreviventes e faz transição cruzada do texto adicionado ou removido.
- `edit` tem duração padrão de `0s`; `patch` tem duração padrão de `300ms` com `ease="spring"`.

## Selecionar um intervalo

```ebi-signature
code.range(name?: String, level?: Number, line?: Number, end_line?: Number,
           column?: Number, character?: Number, length?: Number,
           regex?: String, occurrence?: Number, within?: CodeRange): CodeRange
code.ranges(name?: String, level?: Number, line?: Number, end_line?: Number,
            column?: Number, character?: Number, length?: Number,
            regex?: String, within?: CodeRange): List<CodeRange>
```

`range` exige uma correspondência única (`occurrence` desambigua); `ranges` retorna todas as correspondências. Linhas, colunas, caracteres e ocorrências começam em 1 (`end_line` é inclusivo). Consulte os intervalos novamente após aplicar um `patch`.

| Seletor | Correspondências |
| --- | --- |
| `name="WorkQueue.push"` | Declaração por nome qualificado ou nome simples único. |
| `level=2` | Profundidade na árvore sintática. |
| `line=24, end_line=28` | Intervalo inclusivo de linhas. |
| `line=24, column=8, length=5` | Trecho dentro de uma linha. |
| `character=120, length=8` | Deslocamento global de caracteres e comprimento. |
| `regex=r"return [0-9]+", occurrence=2` | Correspondência de expressão regular. |
| `within=code.range(name="WorkQueue")` | Restringe outro seletor a um intervalo externo. |

## Dobrar e estilizar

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

- `fold` e `unfold` têm duração padrão de `100ms` (atuando no escopo mais interno que contém `selection`).
- `CodeStyle` define `fill`, `background`, `opacity`, `bold`, `italic`, `underline` e `strike`; `CodeTheme` configura regras de captura, cor `selection`, `selection_radius` e `inactive_opacity`; `CodeSpan` sobrescreve intervalos explícitos.
- `code.select()` limpa os destaques; `code.style(spans=[])` limpa as sobrescritas de span.
