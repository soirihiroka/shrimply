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


Pasa código en línea como cuerpo XML literal o mediante `code={source}` con `lang="..."`, o carga un archivo relativo a la escena con `src="file.py"`. Las dimensiones fijas permiten [desplazar](layout.md#overflow-and-scrolling) o [ajustar líneas largas](layout/text.md#wrapping-and-whitespace); consulta [Texto y fuentes](layout/text.md#text-editing-and-cursors) para las opciones de `TextCursor`.

Lenguajes incluidos: Ebi, Python, Rust, JavaScript, TypeScript, TSX, C/C++, JSON, Bash, TOML, YAML, SQL y texto plano.

## Parchear y editar

```ebi-signature
code.edit(text?: String, font?: Font, animation: "morph" | "type" = "morph"): Animation
code.patch(patch?: String, src?: String, animation: "morph" | "type" = "morph",
           file?: String, range?: CodeRange): Animation
selection.edit(code?: String, src?: String, animation: "morph" | "type" = "morph",
               file?: String): Animation
```

- Reemplaza el bloque completo (`code.edit`), un rango seleccionado (`selection.edit`) o aplica un diff unificado (`code.patch`, pasando `src="..."` para leer desde el disco y `file="..."` para diffs de varios archivos).
- `"type"` borra hacia atrás hasta la primera diferencia y escribe el reemplazo; `"morph"` desplaza los tokens que permanecen y aplica fundido cruzado al texto añadido o eliminado.
- `edit` tiene una duración predeterminada de `0s`; `patch` tiene una duración predeterminada de `300ms` con `ease="spring"`.

## Seleccionar un rango

```ebi-signature
code.range(name?: String, level?: Number, line?: Number, end_line?: Number,
           column?: Number, character?: Number, length?: Number,
           regex?: String, occurrence?: Number, within?: CodeRange): CodeRange
code.ranges(name?: String, level?: Number, line?: Number, end_line?: Number,
            column?: Number, character?: Number, length?: Number,
            regex?: String, within?: CodeRange): List<CodeRange>
```

`range` requiere una coincidencia única (`occurrence` desambigua); `ranges` devuelve todas las coincidencias. Las líneas, columnas, caracteres y apariciones comienzan en 1 (`end_line` es inclusivo). Vuelve a consultar los rangos después de aplicar un `patch`.

| Selector | Coincidencias |
| --- | --- |
| `name="WorkQueue.push"` | Declaración por nombre cualificado o nombre simple único. |
| `level=2` | Profundidad en el árbol sintáctico. |
| `line=24, end_line=28` | Intervalo de líneas inclusivo. |
| `line=24, column=8, length=5` | Tramo dentro de una línea. |
| `character=120, length=8` | Desplazamiento global de caracteres y longitud. |
| `regex=r"return [0-9]+", occurrence=2` | Coincidencia de expresión regular. |
| `within=code.range(name="WorkQueue")` | Restringe otro selector a un rango exterior. |

## Plegar y dar estilo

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

- `fold` y `unfold` tienen una duración predeterminada de `100ms` (actuando sobre el ámbito más interno que contiene a `selection`).
- `CodeStyle` establece `fill`, `background`, `opacity`, `bold`, `italic`, `underline` y `strike`; `CodeTheme` configura reglas de captura, color de `selection`, `selection_radius` e `inactive_opacity`; `CodeSpan` sobrescribe rangos explícitos.
- `code.select()` borra los resaltados; `code.style(spans=[])` borra las sobrescrituras de tramos.
