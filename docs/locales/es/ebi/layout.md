# Disposición

`Box` es el contenedor de disposición general y rectángulo redondeado de Ebi. Organiza los elementos hijos mediante flujo flexbox, recorta y desplaza el contenido que desborda y comparte utilidades de tipografía, desbordamiento y dimensionamiento con [Texto y fuentes](layout/text.md), [Código](code.md) y [Matemáticas (TeX)](layout/tex.md).

Para acabados de superficie (`Material.*`) y efectos de píxeles en GPU (`Effect`) en cajas, consulta [Materiales y efectos](graphics/materials-and-effects.md). Para distribuir acciones en el tiempo usando el mismo modelo de flujo, consulta [Animación](animation.md).

```ebi-demo-open
fn tiles(): List<Element> {
    return [
        <Box w-26 h-full shrink-0 rounded-5 bg-blue3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-purple3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-orange3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-green3/>,
    ]
}

let row_count = 4
let label_height = 15pt
let section_gap = 5pt

fn caption(label: String): Element {
    return <Text text-sm height={label_height} fill="light1">{label}</Text>
}

mut compression = 0
sig row_width = 100% - 42% * compression
sig row_height = 32pt - 6pt * compression
sig column_width = 100% - 18% * compression
sig column_height = row_count * row_height + (row_count - 1) * (label_height + 2 * section_gap)

<Box w-94% h-244 p-10 gap-12 flex-row items-start rounded-xl bg-dark4
    x_align={Align.Center} y_align={Align.Center}>
    <Box w-70% shrink-0 flex-col gap={section_gap}>
        {caption("Fixed gap")}
        <Box width={row_width} height={row_height} p-6 flex-row gap-10 items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Space between")}
        <Box width={row_width} height={row_height} p-6 flex-row justify-between items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Space around")}
        <Box width={row_width} height={row_height} p-6 flex-row justify-around items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Row growth")}
        <Box width={row_width} height={row_height} p-6 gap-10 flex-row rounded-8 bg-dark3>
            <Box w-26 h-full shrink-0 rounded-5 bg-blue3/>
            <Box basis-48 grow h-full rounded-5 bg-purple3/>
            <Box basis-52 flex_grow={2} h-full rounded-5 bg-orange3/>
            <Box w-26 h-full shrink-0 rounded-5 bg-green3/>
        </Box>
    </Box>
    <Box grow flex-col gap={section_gap}>
        {caption("Column growth")}
        <Box width={column_width} height={column_height} p-6 gap-6 flex-col items-center rounded-8 bg-dark3>
            <Box w-26 h-18 shrink-0 rounded-5 bg-blue3/>
            <Box w-26 basis-60 grow rounded-5 bg-purple3/>
            <Box w-26 basis-60 flex_grow={2} rounded-5 bg-orange3/>
            <Box w-26 h-18 shrink-0 rounded-5 bg-green3/>
        </Box>
    </Box>
</Box>

wait(450ms)
animate(compression, to=1, duration=1100ms, ease="smootherstep")
wait(450ms)
animate(compression, to=0, duration=1100ms, ease="smootherstep")
```


## Organizar elementos hijos

Un `Box` simple es transparente, llena el ancho disponible y apila sus elementos hijos en vertical. Añadir `flex-row` (o `flex`) cambia a flujo flex horizontal, y `flex-col` cambia a flujo flex vertical. Un contenedor flex sin ancho explícito se encoge para ajustarse a su contenido; añade `w-full` cuando deba abarcar todo el ancho del contenedor padre.

| Utilidad o atributo | Efecto |
| --- | --- |
| `flex-row` (`flex`), `flex-col` | Dirección flex horizontal o vertical (`flex_direction`). |
| `gap-8`, `p-16` | Espacio entre elementos hijos (`gap`) o dentro de la caja (`padding`). |
| `items-start`, `items-center`, `items-end` | Alineación en el eje transversal (`align={Align.Center}`). |
| `justify-start`, `justify-center`, `justify-end`, `justify-between`, `justify-around` | Distribución en el eje principal (`justify={Justify.SpaceBetween}`). |
| `grow`, `grow-0`, `shrink`, `shrink-0`, `basis-80`, `flex-1`, `flex-none` | Crecimiento, contracción y tamaño inicial en el eje principal (`flex_grow`, `flex_shrink`, `flex_basis`). |
| `flex-wrap` | Envuelve los elementos hijos en líneas adicionales cuando se agota el espacio (`wrap=true`). |

## Tamaño, alineación y posición

```ebi-demo-open
fn tile(width: Length, color: Color): Element {
    return <Box width={width} h-26 shrink-0 rounded-5 fill={color}/>
}

mut wrap_width = 100%

<Box w-94% p-12 gap-7 flex-col items-start rounded-xl bg-dark4
    x_align={Align.Center} y_align={Align.Center}>
    <Text text-sm fill="light1">Fixed, growing, and percentage widths</Text>
    <Box w-full h-42 p-6 gap-6 flex-row rounded-8 bg-dark3>
        <Box w-66 h-full shrink-0 rounded-5 bg-blue4 flex-row items-center justify-center>
            <Text text-sm fill="light1">66pt</Text>
        </Box>
        <Box basis-48 grow h-full rounded-5 bg-purple4 flex-row items-center justify-center>
            <Text text-sm fill="light1">Grow</Text>
        </Box>
        <Box w-28% h-full rounded-5 bg-green5 flex-row items-center justify-center>
            <Text text-sm fill="light1">28%</Text>
        </Box>
    </Box>
    <Text text-sm fill="light1">Wrapping fixed-width tiles</Text>
    <Box width={wrap_width} p-6 gap-6 flex-row flex-wrap rounded-8 bg-dark3>
        {tile(50pt, Color("blue3"))}
        {tile(66pt, Color("purple3"))}
        {tile(42pt, Color("orange3"))}
        {tile(58pt, Color("green3"))}
        {tile(46pt, Color("red3"))}
        {tile(62pt, Color("yellow3"))}
    </Box>
</Box>

wait(600ms)
animate(wrap_width, to=55%, duration=900ms, ease="smootherstep")
wait(600ms)
animate(wrap_width, to=100%, duration=900ms, ease="smootherstep")
```

- `w-240` y `h-100` establecen tamaños en puntos. `w-full` y `h-full` se expanden al `100%` del cuadro de contenido del padre (o del lienzo en el nivel superior); añade `shrink-0` en una fila flex para evitar que se encoja. Las utilidades de porcentaje como `w-28%` también funcionan directamente en las etiquetas.
- `x_align={Align.Center}` y `y_align={Align.End}` anclan un elemento dentro de su espacio, y `position={[x, y]}` lo desplaza mediante longitudes o porcentajes.
- `absolute` (`position_mode="absolute"`) superpone un elemento sin reservar espacio en el flujo del padre (`relative` es el valor predeterminado).
- Llama a `bg(Color("dark5"))` (incluso con un color reactivo `sig`) para establecer el color de fondo de la escena; usa `bg(Color("transparent"))` para composición transparente sobre pistas inferiores en Shrimply.

## Utilidades de estilo

Las etiquetas XML aceptan atributos de utilidad concisos que se traducen directamente a parámetros tipados del elemento. Los atributos explícitos `name={value}` siempre sobrescriben los valores predeterminados de las utilidades.

| Categoría | Utilidades | Equivale a |
| --- | --- | --- |
| Ajustes preestablecidos de superficie | `card`, `raised`, `pill`, `suggested`, `destructive` | `radius`, `fill` y `padding` preconfigurados (`card` = 12pt de radio/relleno sobre `card_bg_dark`; `pill` = radio completo + 8pt de relleno). |
| Radio de esquina | `rounded-none`, `rounded-sm` (4pt), `rounded` (8pt), `rounded-lg` (12pt), `rounded-xl` (18pt), `rounded-full`, `rounded-N` | `radius` en puntos (o `"full"`). Combínalo con `corner_style="continuous"` en `Box` para esquinas tipo superelipse. |
| Relleno y degradados | `bg-COLOR`, `bg-linear-to-{t,tr,r,br,b,bl,l,tl}` + `from-*` / `via-*` / `to-*` | `fill` sólido o `LinearGradient`; consulta [Colores y degradados](graphics.md#linear-gradients). |
| Bordes | `border` (1pt), `border-N`, `border-COLOR` | `border_width` en puntos y `border_color`. |
| Tamaño y espaciado | `w-N`, `w-N%`, `w-full`, `h-N`, `h-N%`, `h-full`, `basis-N`, `p-N`, `gap-N` | `width`, `height`, `flex_basis`, `padding` y `gap`. |
| Tipografía | `text-sm` (12pt), `text-base` (16pt), `text-lg` (20pt), `text-xl` (24pt), `title` (32pt), `text-COLOR` | `font_size` y `fill` de texto; consulta [Texto y fuentes](layout/text.md). |
| Ajuste de línea y desbordamiento | `whitespace-*`, `wrap-*`, `overflow-*`, `overflow-x-*`, `overflow-y-*` | Reglas de ajuste de texto y recorte de desplazamiento. |

## Desbordamiento y desplazamiento

Define `overflow` (o `overflow_x` y `overflow_y`) en un `Box` para recortar elementos hijos y animar desplazamientos:

- `"auto"`: muestra una barra de desplazamiento cuando el contenido desborda
- `"scroll"`: muestra siempre una barra de desplazamiento
- `"hidden"`: recorta el contenido y permite desplazarlo por código sin barra de desplazamiento
- `"visible"`: permite que los elementos hijos se extiendan más allá de la caja (ambos ejes deben ser `"visible"`)

```ebi-demo-open
fn Row(label: String, color: String): Element {
    return <Box shrink-0 p-12 rounded-lg fill={Color(color)}>
        <Text text-lg>{label}</Text>
    </Box>
}

let viewport = <Box w-54% h-52% flex-col p-10 gap-8 rounded-xl bg-card_bg_dark
    overflow-y-auto x_align={Align.Center} y_align={Align.Center}>
    {Row("01 · Start", "blue4")}
    {Row("02 · Keep going", "purple4")}
    {Row("03 · Almost there", "green5")}
    {Row("04 · End", "orange5")}
</Box>
viewport
wait(400ms)
viewport.scroll_to(y=100%, duration=1.3s, ease="smootherstep")
wait(400ms)
viewport.scroll_to(y=0%, duration=1.3s, ease="smootherstep")
```

```ebi-signature
view.scroll_to(
    to?: List<Length, 2> | List<Percent, 2>,
    x?: Length | Percent, y?: Length | Percent,
    line?: Number, range?: CodeRange,
    align: "nearest" | "start" | "center" | "end" = "nearest",
    duration: Duration = 300ms, ease: Easing = "spring"
): Animation
```

Pasa `to` para ambos ejes, `x` o `y` para un solo eje, o `line` / `range` en un bloque [Código](code.md) (números de línea basados en 1). Vincula `scroll={offset}` en varias vistas y anima `offset` con `animate(...)` para desplazarlas de forma sincronizada.

## Anclajes y consultas de disposición

Usa `Attach` para mantener una llamada, insignia o etiqueta anclada a otro elemento mientras se mueve, cambia de tamaño o rota:

```ebi-signature
Attach(
    target: Element,
    child: Element,
    at: List<Percent, 2> = [50%, 50%],
    origin: List<Percent, 2> = [50%, 50%],
    offset: List<Length, 2> = [0pt, 0pt]
): Element
```

`Attach(card, badge, at=[50%, 0%], origin=[50%, 100%], offset=[0pt, -6pt])` sitúa el centro inferior de `badge` a 6 puntos por encima del centro superior de `card` usando sus límites alineados a los ejes tras la disposición y la rotación (excluyendo los hijos que desbordan) y monta ambos elementos. Deja `child.position` en cero y anima `offset` para el movimiento relativo. Para una demostración en vivo que combina `Attach` con una cámara 2D panorámica, consulta [Escenas 2D y 3D](elements/scenes.md#2d-scenes-and-cameras).

Para inspeccionar la geometría estática inicial de la disposición antes del montaje (excluyendo pistas de animación):

| Función | Devuelve |
| --- | --- |
| `element_bounds(item, within=group)` | Puntos `{min, max}` relativos al centro del lienzo. |
| `element_anchor(item, at=[50%, 50%], within=group)` | Punto en un anclaje porcentual sobre los límites de `item`. |
| `local_to_world(item, point, within=group)` | Convierte coordenadas locales de `item` (origen superior izquierdo en `Box`) a coordenadas del lienzo. |
| `world_to_local(item, point, within=group)` | Conversión inversa de coordenadas del lienzo a coordenadas locales de `item`. |

Omitir `within` calcula la disposición de `item` de forma aislada.
