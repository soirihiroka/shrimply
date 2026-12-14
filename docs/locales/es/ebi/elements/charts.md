# Gráficos

Comienza con `Axes()` para una gráfica o `NumberPlane()` para una cuadrícula. Las mismas
coordenadas sitúan curvas, marcadores, guías y etiquetas. Esos elementos visuales son
elementos de Ebi que puedes colocar y animar.

```ebi-demo-open
let ax = NumberPlane(x_range=[-6, 6, 2], y_range=[-2, 2, 1])
let amplitude = reflect(1)
fn wave(x: Number, phase: Number): Number {
    return amplitude * sin(x + phase)
}
mut phase = 0
<Plot axes={ax}>
    {ax.plot(wave, parameter=phase, fill=Color("blue2"))}
    {ax.scatter([[0, wave(0, phase)]], radius=4pt, fill=Color("orange3"))}
</Plot>
animate(phase, to=TAU, duration=3s, ease="linear")
```

Cambia **Amplitud** para ver cómo la curva y el marcador se mueven juntos. Derivan
sus coordenadas de la misma señal. Al mover
el `Plot`, se mueven sus ejes y todos sus elementos hijos juntos. Cada serie también puede
montarse y animarse como un elemento independiente. Un gráfico utiliza el
rango del eje x a menos que le proporciones un `x_range` separado. Para los ejes, un tercer valor del rango
es el paso de las marcas. En el rango de muestreo de un gráfico, controla el paso
de muestreo. Longitudes de Ebi como `320pt` definen `x_length` e `y_length`.

## Guías de gráficos

- <span id="plot-functions-data-and-annotations"></span>[Funciones y datos](charts/functions-and-data.md) abarca ejes, curvas, puntos y anotaciones.
- <span id="show-a-distribution"></span><span id="choose-a-plot"></span>[Distribuciones](charts/distributions.md) abarca histogramas, estimaciones de densidad y gráficos estadísticos.
- <span id="transition-from-a-flat-plot-to-3d"></span><span id="add-a-3d-surface"></span>[Gráficos 3D](charts/3d-plots.md) abarca trayectorias 3D, superficies, campos de flujo y campos vectoriales.
