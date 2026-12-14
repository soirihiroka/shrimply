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

La vista previa sigue una secuencia de edición de Vim. `v` inicia una selección por caracteres,
`l` la extiende, `:%s` reemplaza la coincidencia de la expresión regular, y `zc` y `zo` cierran y abren el
plegado de `summarize`. Cambia `replacement` o prueba `effect = "morph"` en el código fuente.

Asigna un `lang` al código en línea y pásalo como `code={source}` o como un cuerpo XML
literal. Usa `src="file.py"` para cargar un archivo relativo al código fuente de la escena.
Las dimensiones fijas permiten [desplazar el contenido](elements/box.md#scrolling) o [ajustar líneas largas](elements/text.md).

`Code` usa tipografía monoespaciada de forma predeterminada. `Text` usa sans-serif de forma predeterminada.

Ambos aceptan una lista de cursores. Las líneas y columnas comienzan en 1. Un cursor `"bar"`
marca un punto de inserción. Un cursor `"block"` cubre el siguiente carácter de forma
predeterminada. Establece `color`, `width` o `radius` para personalizar cualquiera de las dos formas.

```ebi
<Text cursors={[
    TextCursor(1, 1, shape="block", color=Color("#62a0ea66")),
    TextCursor(1, 6, width=2pt, radius=1pt),
]}>Ready</Text>
```

## Parchear y editar

`CodeStyle`, `CodeTheme` y `CodeSpan` nombran los registros devueltos por sus
constructores homónimos. `Text.edit` y `Code.edit` tienen una duración predeterminada de `0s`.
El plegado y desplegado tienen una duración predeterminada de `100ms`. Otros métodos temporizados tienen `300ms` por defecto.
Establece `ease` para cambiar el ritmo de una
edición temporizada. Su valor predeterminado es `"spring"`.

```ebi-signature
view.edit(text?: String, font?: Font, animation: EditAnimation = "morph"): Animation
code.patch(patch?: String, src?: String, animation: EditAnimation = "morph",
           file?: String, range?: CodeRange): Animation
selection.edit(code?: String, src?: String, animation: EditAnimation = "morph",
               file?: String): Animation
```

Usa `edit(text, font=...)` en un `Text` o `Code` para reemplazar su
contenido en la línea de tiempo. Usa `edit(font=...)` para cambiar la fuente y mantener el
texto actual. Para texto controlado por una señal, vincula la fuente a una señal para cambiarla
a lo largo del tiempo. Un `Code` resalta el reemplazo en su lenguaje
actual. Usa `selection.edit(code=...)` para reemplazar un rango de código fuente, o pasa una
cadena de diff unificado a `code.patch(patch=...)`. Cualquiera de los dos métodos acepta un archivo de
reemplazo o de parche mediante `src=...` en lugar de contenido en línea.
Especifica `file` cuando el diff contenga cambios para múltiples archivos.

* `type` conserva el prefijo compartido de un tramo modificado, borra hacia atrás hasta la primera diferencia y luego escribe el reemplazo.
* `morph` mueve el texto que permanece y desvanece los caracteres que entran o salen.

`EditAnimation` es `"type" | "morph"`. Los métodos temporizados aceptan un `Easing` como `"linear"` o `"smooth"`.

## Seleccionar un rango

```ebi-signature
code.range(name?: String, level?: Number, line?: Number, end_line?: Number,
           column?: Number, character?: Number, length?: Number,
           regex?: String, occurrence?: Number, within?: CodeRange): CodeRange
code.ranges(name?: String, level?: Number, line?: Number, end_line?: Number,
            column?: Number, character?: Number, length?: Number,
            regex?: String, within?: CodeRange): List<CodeRange>
```

`range` necesita un selector y una coincidencia única. `ranges` devuelve todas las coincidencias,
posiblemente vacío; `occurrence` solo está disponible en `range`.

| Selector | Significado |
| --- | --- |
| `name="WorkQueue.push"` | Nombre de declaración cualificado; un nombre simple único también funciona. |
| `level=2` | Profundidad sintáctica. |
| `line=24, end_line=28` | Intervalo de líneas de código fuente. |
| `line=24, column=8, length=5` | Texto dentro de una línea de código fuente. |
| `character=120, length=8` | Texto en un desplazamiento global de caracteres. |
| `regex="return [0-9]+", occurrence=2` | Una coincidencia de expresión regular; usa cadenas sin formato (*raw strings*) para las llaves en expresiones regulares. |
| `within=code.range(name="WorkQueue")` | Restringe otro selector a este intervalo. |

Las líneas, columnas, caracteres y ocurrencias comienzan en 1. El selector `end_line`
incluye esa línea; los extremos de `CodeRange` devueltos son exclusivos.
Los rangos vinculados pertenecen a una vista o revisión. Vuelve a consultar después de un parche; las cadenas
en línea se resuelven cuando se coloca su animación.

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

El primer plegado y desplegado usan `"collapse"` y `"expand"` de forma predeterminada. La altura
visible del cuerpo cambia a medida que se mueven las líneas inferiores. El segundo par usa `"fade"`
para hacer un fundido cruzado entre las disposiciones. Prueba `alternate = "morph"` para mover el texto que permanece y
desvanecer las partes modificadas.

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

Los plegados afectan a un ámbito de forma independiente. Una selección de línea o de expresión regular elige su
ámbito contenedor más interno. Las mismas opciones de animación funcionan con
`code.fold(range=selection)` y `code.unfold(range=selection)`.

`CodeStyle` acepta relleno, fondo, opacidad, negrita, cursiva, subrayado y
tachado; `CodeTheme` aplica reglas de captura con nombre, y `CodeSpan` sobrescribe
rangos de código fuente explícitos. Los spans posteriores tienen prioridad. `code.select()` limpia la selección;
`code.style(spans=[])` limpia las sobrescrituras de spans.

Establece `selection` en `CodeTheme` para controlar el color y el canal alfa del resaltado,
y `selection_radius` para controlar el radio de sus esquinas. Usa
`code.style(theme=..., duration=...)` para animar cualquiera de los cambios mientras un rango
está seleccionado. Establece `inactive_opacity=1` para mantener el código circundante a opacidad completa.

Los números de línea y los indicadores de ámbito están ocultos de forma predeterminada. Anímalos con
`code.style(line_numbers=true, scope_indicators=true)`. Los cheurones de ámbito rotan
al plegarse. Una propiedad controlada por una señal debe cambiarse a través de su entrada,
en lugar de un segundo escritor de estilo o parche.

Lenguajes incluidos: Ebi, Python, Rust, JavaScript, TypeScript, TSX, C/C++, JSON,
Bash, TOML, YAML, SQL y texto plano. El código mostrado que no sea válido permanece visible
con diagnósticos de sintaxis.
