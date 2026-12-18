# Formas e iconos

## Trazados vectoriales

Usa `Path` para dibujar polilíneas, arcos circulares y formas vectoriales cerradas. Cada segmento comienza donde terminó el anterior: `{to = [x, y]}` dibuja una línea recta y `{center = [cx, cy], sweep = angle}` barre un arco alrededor de `center` (los ángulos positivos avanzan en sentido horario; `360deg` dibuja un círculo completo).

```ebi-demo-open
mut turn = 0.25

let ribbon = Path(
    position = [-145pt, 0pt],
    start = [-38pt, 34pt],
    segments = [
        { to = [-38pt, -12pt] },
        { center = [-19pt, -12pt], sweep = 180deg },
        { to = [0pt, 12pt] },
        { center = [19pt, 12pt], sweep = -180deg },
        { to = [38pt, -34pt] },
    ],
    width = 6pt,
    cap = "round",
    fill = LinearGradient(
        angle = 35deg,
        stops = [{ offset = 0, color = Color("blue2") }, { offset = 1, color = Color("green2") }]
    )
)

let arch = Path(
    position = [0pt, 0pt],
    start = [-32pt, 34pt],
    segments = [
        { to = [-32pt, -2pt] },
        { center = [0pt, -2pt], sweep = 180deg },
        { to = [32pt, 34pt] },
    ],
    closed = true,
    fill = LinearGradient(
        angle = 135deg,
        stops = [{ offset = 0, color = Color("purple2") }, { offset = 1, color = Color("purple4") }]
    )
)

let track = Path(
    position = [145pt, 0pt],
    start = [0pt, -36pt],
    segments = [{ center = [0pt, 0pt], sweep = 360deg }],
    closed = true,
    width = 6pt,
    fill = Color("dark2")
)
let sweep = Path(
    position = [145pt, 0pt],
    start = [0pt, -36pt],
    segments = [{ center = [0pt, 0pt], sweep = 360deg }, { center = [0pt, 0pt], sweep = 120deg }],
    width = 6pt,
    cap = "round",
    progress = turn,
    span = 0.25,
    fill = Color("orange3")
)

arch
track
sweep
<Animation>
    <Animation flow="sequence">
        {ribbon.create(duration = 1s)}
        {wait(400ms)}
        {ribbon.uncreate(duration = 1s)}
    </Animation>
    <Animation flow="sequence">
        {arch.scale_to(1.12, duration = 1.2s, ease = "smootherstep")}
        {arch.scale_to(1, duration = 1.2s, ease = "smootherstep")}
    </Animation>
    {animate(turn, to = 1, duration = 2.4s, ease = "linear")}
</Animation>
```

- Los trazados abiertos usan por defecto un trazo de `1pt` (`width=1pt`). Los trazados cerrados (`closed=true`) conectan el punto final con `start` y rellenan su interior a menos que indiques un grosor de trazo `width` explícito.
- `cap` acepta `"butt"` (predeterminado), `"round"` o `"square"`; `join` acepta `"round"` (predeterminado), `"bevel"` o `"miter"`.
- En cualquier `Path` con trazo, `progress` (`0..1`, predeterminado `1`) sitúa el extremo delantero como fracción de la longitud del trazado y `span` (`0..1`, predeterminado `1`) limita la estela visible detrás de él.
- Da estilo a los trazados con [colores o degradados lineales](../graphics.md) y anímalos con [métodos de animación](../animation.md#animation-methods) como `create()`, `write()` y `transform_to(...)`. Para deformar cuadrículas de coordenadas y polilíneas mediante una función de mapeo 2D, consulta [Cuadrículas y trazados deformables](../charts/functions-and-data.md#deformable-grids-and-paths).

## Estelas de movimiento

`TracedPath(marker, window=850ms)` dibuja una estela navegable en el tiempo que sigue la última ventana `window` de `marker.position` (predeterminado `1s`). Monta `marker` después de la estela para dibujarlo encima:

```ebi-scene
../scenes/traced_path.ebi
```

- Centra el marcador (`x_align={Align.Center}`, `y_align={Align.Center}`), usa coordenadas en puntos para `position` y coloca ambos elementos en el nivel superior o dentro de un mismo `Box` de tamaño fijo con `absolute` en el marcador (mantén ambos fuera de listas `sig` reactivas).
- Aumenta `samples` (predeterminado `64`) para curvas más cerradas y estiliza el trazo con `width`, `fill`, `opacity`, `cap` y `join`.

## Iconos

Usa `Icon` para renderizar gráficos vectoriales escalables de los catálogos de iconos incluidos en Ebi, coloreados con `fill` o [utilidades de degradado](../graphics.md#linear-gradients):

```ebi-demo-open
mut folder_size = 56pt

let folder = <Icon
    name="document-open-symbolic"
    set="adw"
    width={folder_size}
    fill="blue2"
    position={[-135pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>
let mail = <Icon
    name="mail"
    set="fluent"
    variant="filled"
    w-56
    fill="light1"
    position={[0pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>
let star = <Icon
    name="star"
    set="material"
    variant="rounded"
    w-60
    bg-linear-to-br
    from-yellow1
    to-orange3
    position={[135pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>

folder
mail
star

<Animation>
    <Animation flow="sequence">
        <Animation>
            {folder.shift([0pt, -28pt], duration = 700ms, ease = "smootherstep")}
            {folder.rotate_to(-14deg, duration = 700ms, ease = "smootherstep")}
            {animate(folder_size, to = 84pt, duration = 700ms, ease = "smootherstep")}
        </Animation>
        {wait(200ms)}
        <Animation>
            {folder.shift([0pt, 28pt], duration = 700ms, ease = "smootherstep")}
            {folder.rotate_to(0deg, duration = 700ms, ease = "smootherstep")}
            {animate(folder_size, to = 56pt, duration = 700ms, ease = "smootherstep")}
        </Animation>
    </Animation>
    <Animation flow="sequence" padding_start={250ms}>
        <Animation>
            {mail.shift([0pt, 24pt], duration = 450ms, ease = "smootherstep")}
            {mail.scale_to(0.85, duration = 450ms, ease = "smootherstep")}
        </Animation>
        <Animation>
            {mail.shift([0pt, -48pt], duration = 650ms, ease = "spring")}
            {mail.scale_to(1.32, duration = 650ms, ease = "spring")}
            {mail.fill_to(Color("green2"), duration = 650ms)}
        </Animation>
        <Animation>
            {mail.shift([0pt, 24pt], duration = 550ms, ease = "smootherstep")}
            {mail.scale_to(1, duration = 550ms, ease = "smootherstep")}
            {mail.fill_to(Color("light1"), duration = 550ms)}
        </Animation>
    </Animation>
    <Animation padding_start={450ms}>
        <Animation flow="sequence">
            <Animation>
                {star.shift([0pt, -26pt], duration = 750ms, ease = "smootherstep")}
                {star.scale_to(1.4, duration = 750ms, ease = "smootherstep")}
            </Animation>
            <Animation>
                {star.shift([0pt, 26pt], duration = 750ms, ease = "smootherstep")}
                {star.scale_to(1, duration = 750ms, ease = "smootherstep")}
            </Animation>
        </Animation>
        {star.rotate_to(360deg, duration = 1.5s, ease = "smootherstep")}
    </Animation>
</Animation>
```

| `set` | Catálogo | `variant` |
| --- | --- | --- |
| `"adw"` (predeterminado) | Adwaita y GNOME Icon Development Kit | `"symbolic"` (sufijo `-symbolic` opcional en `name`) |
| `"fluent"` | Microsoft Fluent UI System Icons | `"regular"` (predeterminado), `"filled"`, `"light"` |
| `"material"` | Google Material Symbols | `"outlined"` (predeterminado), `"rounded"`, `"sharp"`, `"outlined-filled"`, `"rounded-filled"`, `"sharp-filled"` |

Establece una dimensión (`width` o `height`) para escalar proporcionalmente, o ambas para centrar el icono dentro de ese cuadro conservando su relación de aspecto. También puedes llamar a `Icon("search", set="material", width=24pt, fill=Color("blue2"))`.
