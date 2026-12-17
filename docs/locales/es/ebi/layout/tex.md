# Matemáticas

`Tex` compone notación matemática dentro de un [Box](../layout.md) mediante [RaTeX](https://github.com/erweixin/RaTeX) con la [sintaxis de KaTeX](https://katex.org/docs/supported).

```ebi-demo-open
let equation = <Tex font_size={24pt} x_align={Align.Center} y_align={Align.Center}>
    \mathbf{A} = \begin{pmatrix} x^2 & \alpha \\ \beta & \frac{1}{2} \end{pmatrix}
</Tex>
equation.write(duration=750ms)
equation.select(part=r"\\alpha", color=Color("blue2"), duration=350ms)
wait(350ms)
equation.edit(r"\\sqrt{y_1}", part=r"\\alpha", duration=900ms)
wait(650ms)
```

## Composición y fuentes

- Escribe LaTeX multilínea directamente como cuerpo XML de `<Tex>...</Tex>`. Al pasar una expresión de cadena, usa una cadena raw (`r"..."`) para que las llaves se mantengan literales y duplica cada barra invertida de LaTeX, como en `Tex(r"\\sum_{i=1}^n i")`.
- `Tex` usa el estilo en bloque de forma predeterminada (`display=true`). Envuelve las matemáticas en línea con `$...$` / `\(...\)` o pasa `display=false`.
- `font_size` escala la fórmula, `color` establece el color de la tinta matemática, y `fill`, `padding` y la alineación configuran el `Box` contenedor.
- Define `font` como `"math"` (predeterminado), `"serif"`, `"sans-serif"` o `"monospace"`, y `font_weight` como `400` (normal) o `700` (negrita) para glifos sin estilo. Los comandos explícitos de LaTeX como `\mathcal{F}` y `\mathbb{R}` siempre usan sus familias tipográficas de símbolos dedicadas.

## Seleccionar y editar fragmentos

- Llama a `equation.select(part=r"\\alpha", color=Color("blue2"))` para resaltar una subexpresión completa (como `x^2`, `\alpha` o `\frac{1}{2}`), y `equation.select()` para borrar el resaltado. Pasa `occurrence=2` para seleccionar la segunda coincidencia en orden de aparición en el código fuente.
- Llama a `equation.edit(new_formula)` para reemplazar toda la expresión, o añade `part=...` (y opcionalmente `occurrence=...`) para sustituir un único fragmento. Los fragmentos sin cambios se deslizan suavemente hacia sus nuevas posiciones, los delimitadores cambian de tamaño de forma continua, la tinta de reemplazo aparece tras desvanecerse la tinta eliminada y cualquier selección activa se limpia automáticamente.

## Emparejar términos entre ediciones

Pasa `matches=[{from=..., to=...}]` a `equation.edit(...)` para indicar cómo se corresponden los términos entre la fórmula antigua y la nueva. Una cadena simple selecciona la primera aparición; `{part="x", occurrence=2}` selecciona una aparición específica. Los fragmentos emparejados en cada lado deben ser visibles, completos y disjuntos:

```ebi-scene
../scenes/tex_matching.ebi
```
