# Formas e iconos

Usa `Path` para dibujar líneas, arcos, círculos y formas cerradas. Cada segmento comienza en el punto final anterior. Una línea indica su punto final con `to`. Un arco indica su `center` y `sweep`. La distancia desde el punto actual hasta el centro define el radio. Los ángulos positivos barren en sentido horario, los ángulos negativos en sentido antihorario y 360 grados forman un círculo completo.

```ebi-demo-open
Path(start = [-52pt, -24pt], segments = [
    {to = [0pt, -24pt]},
    {center = [0pt, 0pt], sweep = 90deg},
    {to = [24pt, 32pt]},
], width = 6pt, cap = "round", fill = Color("blue2"))

Path(position = [95pt, 0pt], start = [24pt, 0pt],
    segments = [{center = [0pt, 0pt], sweep = 360deg}],
    closed = true, fill = Color("purple3"))
```

Un trazado abierto usa un trazo de 1pt de forma predeterminada. Establece `width` para cambiarlo. Un trazado cerrado une su primer y último punto y rellena el área encerrada a menos que establezcas un ancho de trazo. `cap` acepta `"butt"` (predeterminado), `"round"` o `"square"`. `join` acepta `"round"` (predeterminado), `"bevel"` o `"miter"`.

Usa [colores y degradados](../types/colors.md) para el relleno y [métodos de animación](../animation.md#animation-methods) para mover o revelar trazados. Usa `Box` para elementos rectangulares que también necesiten diseño o esquinas redondeadas.

## Iconos

Usa `Icon` para dibujar desde un conjunto de iconos incluido. Usa `fill` o utilidades de degradado para colorear la ilustración, incluidos sus trazos. Los iconos son trazados vectoriales y escalan con la escena.

```ebi-demo-open
<Box w-240 h-100 rounded-xl bg-dark4 flex-row items-center justify-center gap-20
    x_align={Align.Center} y_align={Align.Center}>
    <Icon name="document-open-symbolic" set="adw" w-40 fill="blue2"/>
    <Icon name="mail" set="fluent" variant="filled" w-40 fill="light1"/>
    <Icon name="star" set="material" variant="rounded" w-52 h-40
        bg-linear-to-br from-yellow1 to-orange3/>
</Box>
```

| `set` | Ilustración | `variant` |
| --- | --- | --- |
| `adw` (predeterminado) | Adwaita y el GNOME Icon Development Kit | `symbolic` |
| `fluent` | Microsoft Fluent UI System Icons | `regular` (predeterminado), `filled`, `light` |
| `material` | Google Material Symbols | `outlined` (predeterminado), `rounded`, `sharp`, `outlined-filled`, `rounded-filled`, `sharp-filled` |

Los nombres de Adwaita admiten el sufijo opcional `-symbolic`. Fluent y Material usan nombres como `mail`, `arrow_left` y `calendar_month`. La disponibilidad varía según el icono y la variante. La API admite ilustraciones basadas en trazados y notifica un error para los iconos que requieren imágenes incrustadas o efectos SVG.

Un icono usa su tamaño original de forma predeterminada. Establece `width` o `height` para dimensionarlo proporcionalmente. Si se establecen ambos, la ilustración se centra dentro del marco y conserva su relación de aspecto. Los iconos aceptan las propiedades habituales de diseño y animación de los elementos, incluidas opacidad, rotación y escala. También puedes llamar a `Icon("search", set = "material", width = 24pt, fill = Color("blue2"))`.
