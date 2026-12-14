# Caja y disposición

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

Al cambiar el tamaño de las cajas, `gap-10` mantiene los mosaicos de la primera fila separados por 10 puntos.
`justify-between` coloca el espacio disponible entre los mosaicos. Con
`justify-around`, los espacios exteriores miden la mitad que los espacios entre mosaicos.

En los ejemplos de crecimiento, los mosaicos azul y verde conservan su tamaño en el eje principal con
`shrink-0`. Los mosaicos morado y naranja parten de sus tamaños `basis-*` y
se encogen cuando falta espacio. Cuando hay espacio para crecer, el naranja ocupa el doble de
espacio adicional que el morado. Esto cambia los anchos en la fila y las alturas en la columna.

Usa [Animación](../animation.md) para organizar cuándo se reproducen las acciones. Su espacio entre elementos y su relleno usan duraciones.

## Organizar elementos hijos

Una `Box` es transparente de forma predeterminada y apila sus elementos hijos verticalmente. Una `Box` simple ocupa el ancho disponible y toma su altura de sus elementos hijos. Usa `flex-row` para un flujo horizontal o `flex-col` para un flujo flex vertical. Una caja flex sin ancho se ajusta a su contenido dentro del ancho disponible. Añade `w-full` para llenar ese espacio.

| Atributos útiles | Efecto |
| --- | --- |
| `gap-8`, `p-16` | Añaden espacio entre elementos hijos o alrededor del contenido. |
| `items-start`, `items-center`, `items-end` | Alinean los elementos hijos en el eje transversal del flujo. |
| `justify-start`, `justify-center`, `justify-end`, `justify-between`, `justify-around` | Distribuyen los elementos hijos a lo largo del flujo. |
| `grow`, `shrink`, `basis-80` | Controlan cómo un elemento hijo utiliza el espacio disponible. |
| `flex-wrap` | Inician una nueva fila o columna cuando los elementos hijos se quedan sin espacio. |

## Dimensionar y posicionar elementos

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

El primer mosaico mantiene su ancho de 66 puntos. El segundo parte de una base de 48 puntos y crece hacia el espacio libre. El tercero comienza en el 28 % del ancho de contenido de la fila. En la segunda fila, `flex-wrap` mueve los mosaicos a nuevas líneas a medida que el contenedor se estrecha.

Usa `w-240` o `h-100` para establecer un tamaño en puntos. Al igual que en Tailwind, `w-full` es una abreviatura de `width={100%}`. Usa el ancho de contenido del elemento padre después del relleno, o el ancho del lienzo para un elemento de nivel superior. En una fila flex puede encogerse para compartir espacio con sus elementos hermanos. Usa `shrink-0` cuando el elemento deba conservar su ancho completo.

Usa `width={60%}` para otros porcentajes o `h-full` para llenar la altura definida del elemento padre. Los atributos explícitos anulan las utilidades.

Usa `x_align={Align.Center}` o `y_align={Align.End}` para alinear el propio elemento. `position={[x, y]}` lo desplaza. Un elemento hijo con `absolute` puede superponerse a sus elementos hermanos sin ocupar espacio en el flujo. Para una caja recortada y desplazable, consulta [Desplazamiento](#scrolling).

## Materiales de superficie

Una `Box` acepta un `material` junto con sus atributos de disposición habituales.
`corner_style="continuous"` suaviza la transición de cada borde recto
hacia la esquina.

```ebi-demo-open
fn<sig> sheen(ctx: ShaderContext, sig sweep: Number, shade: Color, shine: Color): Color {
    let light = max(0, 1 - 4 * abs(ctx.u - 0.45 * ctx.v - sweep))
    return Rgb(
        lerp(shade.to_rgb().red, shine.to_rgb().red, light),
        lerp(shade.to_rgb().green, shine.to_rgb().green, light),
        lerp(shade.to_rgb().blue, shine.to_rgb().blue, light),
    )
}

mut progress = 0.12
sig sweep = -0.42 + 1.46 * progress
let glass = Material.glass(blur = 4pt, refraction = 14pt, tint = Color("yellow1").alpha(24%))
let press_example = <Box w-full h-108 rounded-18 corner_style="continuous" fill="purple5"/>
let highlight = sheen(sweep = sweep, shade = Color("dark4"), shine = Color("blue1"))

<Box w-full h-full p-14 gap-10 flex-row items-center fill="dark4">
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Glass</Text>
        <Box w-full h-108 rounded-14 flex-row items-center justify-center fill="dark3" overflow="hidden">
            <Box absolute w-full h-full p-6 gap-5 flex-row>
                <Box flex-1 h-full rounded-3 fill="orange1"/>
                <Box flex-1 h-full rounded-3 fill="blue2"/>
                <Box flex-1 h-full rounded-3 fill="green1"/>
                <Box flex-1 h-full rounded-3 fill="purple2"/>
                <Box flex-1 h-full rounded-3 fill="yellow1"/>
            </Box>
            <Box w-76% h-66% rounded-18 corner_style="continuous" material={glass}/>
        </Box>
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Press ripple</Text>
        {press_example}
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Shader</Text>
        <Box w-full h-108 rounded-18 corner_style="continuous" material={Material.shader(shader = highlight)}/>
    </Box>
</Box>

<Animation flow="parallel">
    {press_example.ripple(tint = Color("purple1").alpha(85%), origin = [0.27, 0.58], grain = 0.65)}
    {animate(progress, to = 1, duration = 1.8s, ease = "linear")}
</Animation>
wait(350ms)
```

- `Material.glass` muestrea el dibujo previo en la misma capa. Refracta
  y desenfoca el fondo. El borde iluminado y el bisel más oscuro responden al
  brillo del fondo teñido. Establece `blur` en la desviación estándar gaussiana
  en puntos y `refraction` en la curvatura máxima en puntos.
  Cambia el canal alfa del tinte para ajustar su intensidad.
- `Material.shader` ejecuta una función de GPU directamente sobre la superficie de la caja.
  Un argumento `sig` vinculado actualiza el shader a medida que cambia la señal.
  Consulta [Funciones de GPU](../functions.md#gpu-functions) para ver los campos de `ShaderContext`.

### Papel

`Material.paper` muestra fibras finas y un tenue ruido de gradiente sobre una lámina
lisa. Establece `color` para el tono base de la lámina, `grain` de 0 a 1 para
la intensidad de la textura y `scale` de 0.01 a 100 para escalar la textura. El
acabado se mueve y rota junto con su caja.

Establece `seed` en un número entero para obtener un patrón repetible. Las semillas fraccionarias
mezclan patrones vecinos. El papel azul de abajo anima `seed` de 0
a 2 y de vuelta.

```ebi-demo-open
let white = Material.paper()
let blue = Color("blue1")
mut seed = 0
sig blue_paper = Material.paper(color = blue, seed = seed)

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Paper</Text>
        <Box w-full h-144 rounded-4 material={white}/>
    </Box>
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Blue paper</Text>
        <Box w-full h-144 rounded-4 material={blue_paper}/>
    </Box>
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Eggshell</Text>
        <Box w-full h-144 rounded-4 material={Material.eggshell(color = blue)}/>
    </Box>
</Box>

animate(seed, to = 2, duration = 3s, ease = "linear")
animate(seed, to = 0, duration = 3s, ease = "linear")
```

### Cáscara de huevo

`Material.eggshell` da a la superficie un acabado fino y granulado con una suave
variación tonal bajo los granos. La muestra de la derecha usa el mismo azul que el
papel de al lado. El acabado de cáscara de huevo acepta los mismos controles `color`, `grain` y `scale`.

### Mármol

`Material.marble` dibuja piedra con vetas suaves. `color` y `vein` toman de forma predeterminada
`light1` y `light5` de Adwaita. `contrast` define la intensidad de las vetas de 0 a 1 y
su valor predeterminado es 0.35. `scale` define el tamaño del patrón de 0.01 a 100, donde
valores mayores dan un espaciado más amplio. Las vetas permanecen fijas a la caja cuando se
mueve o rota.

```ebi-demo-open
let cool = Material.marble(color = Color("blue1"), vein = Color("blue5"), contrast = 0.65)

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Marble</Text>
        <Box w-full h-128 rounded-8 material={Material.marble()}/>
    </Box>
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Blue marble</Text>
        <Box w-full h-128 rounded-8 material={cool}/>
    </Box>
</Box>
```

### Tramado

`Material.hatches` dibuja haces superpuestos de finos trazos de tinta sobre el
relleno de la caja. El valor predeterminado coloca 50 trazos por cada 100 puntos, cada uno de 0.45 puntos
de grosor, en direcciones variables alrededor de `45deg`. Cambia `density` para ajustar
el espaciado, `width` para ajustar el grosor y `length` para escalar los
haces. `roughness` varía las direcciones de los trazos de 0 a 1. Establece
`crosshatch = false` para un único conjunto de direcciones.

```ebi-demo-open
let ink = Color("dark4").alpha(72%)
<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Crosshatch</Text>
        <Box w-full h-128 rounded-8 fill="light2" material={Material.hatches(color = ink)}/>
    </Box>
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">One main angle</Text>
        <Box w-full h-128 rounded-8 fill="light2"
            material={Material.hatches(color = ink, crosshatch = false)}/>
    </Box>
</Box>
```

## Efectos de onda

`box.ripple()` reproduce una onda de pulsación transitoria sobre una caja. Comienza en
`origin`, cuyo valor predeterminado es el centro. Usa `[0, 0]` para la esquina superior izquierda
o `[1, 1]` para la esquina inferior derecha. Establece `tint` para cambiar el color y
`grain=0` para eliminar los destellos del borde.

El valor predeterminado dura `825ms` con una pulsación `fast_out_slow_in` de Android
y una liberación lineal. Establece `duration` para escalar ambas fases, o proporciona
`ease` para controlar la onda durante todo el efecto. La interpolación puede ser un
nombre como `"linear"` o una [Curva](../types/curves.md) escalar que asigna
el tiempo normalizado al progreso de la onda de 0 a 1.

## Desplazamiento

Establece `overflow` (o `overflow_x` y `overflow_y`) en una `Box` para recortar elementos hijos
y animar la posición de desplazamiento:

- `"auto"` — muestra una barra de desplazamiento cuando el contenido desborda
- `"scroll"` — muestra siempre una barra de desplazamiento
- `"hidden"` — recorta el contenido y permite desplazarse mediante programación
- `"visible"` — permite que los elementos hijos se extiendan más allá de la caja (ambos ejes deben estar en `"visible"`)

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

Usa `to` para ambos ejes, `x` o `y` para un solo eje, o `line` / `range` con
[Código](../code.md) (los números de línea comienzan en 1). Establece `scroll={offset}` en
múltiples vistas y anima `offset` con `animate(...)` para desplazarlas de forma sincronizada.
