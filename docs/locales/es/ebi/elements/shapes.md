# Formas e iconos

## Trazados vectoriales

Usa `Path` para dibujar polilíneas, arcos circulares y formas vectoriales cerradas. Cada segmento comienza donde terminó el anterior: `{to = [x, y]}` dibuja una línea recta y `{center = [cx, cy], sweep = angle}` barre un arco alrededor de `center` (los ángulos positivos avanzan en sentido horario; `360deg` dibuja un círculo completo).

```ebi-demo-open
mut head = 0.25

Path(start=[-110pt, -24pt], segments=[
    {to=[-58pt, -24pt]},
    {center=[-58pt, 0pt], sweep=90deg},
    {to=[-34pt, 32pt]},
], width=6pt, cap="round", fill=Color("blue2"))

Path(position=[18pt, 0pt], start=[26pt, 0pt],
    segments=[{center=[0pt, 0pt], sweep=360deg}],
    closed=true, fill=Color("purple3"))

Path(position=[102pt, 0pt], start=[28pt, 0pt],
    segments=[{center=[0pt, 0pt], sweep=360deg}],
    closed=true, width=5pt, cap="round", progress=head, span=0.35, fill=Color("orange3"))

animate(head, to=1, duration=1.8s, ease="linear")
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
<Box w-240 h-100 rounded-xl bg-dark4 flex-row items-center justify-center gap-20
    x_align={Align.Center} y_align={Align.Center}>
    <Icon name="document-open-symbolic" set="adw" w-40 fill="blue2"/>
    <Icon name="mail" set="fluent" variant="filled" w-40 fill="light1"/>
    <Icon name="star" set="material" variant="rounded" w-52 h-40
        bg-linear-to-br from-yellow1 to-orange3/>
</Box>
```

| `set` | Catálogo | `variant` |
| --- | --- | --- |
| `"adw"` (predeterminado) | Adwaita y GNOME Icon Development Kit | `"symbolic"` (sufijo `-symbolic` opcional en `name`) |
| `"fluent"` | Microsoft Fluent UI System Icons | `"regular"` (predeterminado), `"filled"`, `"light"` |
| `"material"` | Google Material Symbols | `"outlined"` (predeterminado), `"rounded"`, `"sharp"`, `"outlined-filled"`, `"rounded-filled"`, `"sharp-filled"` |

Establece una dimensión (`width` o `height`) para escalar proporcionalmente, o ambas para centrar el icono dentro de ese cuadro conservando su relación de aspecto. También puedes llamar a `Icon("search", set="material", width=24pt, fill=Color("blue2"))`.
