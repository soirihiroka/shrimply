# Gráficos

Comece com `Axes()` para um gráfico ou `NumberPlane()` para uma grade. As mesmas
coordenadas posicionam curvas, marcadores, guias e rótulos. Esses elementos visuais são
elementos do Ebi que você pode posicionar e animar.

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

Altere **Amplitude** para ver a curva e o marcador se moverem juntos. Eles derivam
suas coordenadas do mesmo sinal. Mover
o `Plot` move seus eixos e todos os seus filhos juntos. Cada série também pode
ser montada e animada como um elemento independente. Um gráfico usa o
intervalo do eixo x, a menos que você forneça um `x_range` separado. Para eixos, um terceiro valor
do intervalo define o passo das marcações. No intervalo de amostragem de um gráfico, ele controla o passo de
amostragem. Comprimentos do Ebi como `320pt` definem `x_length` e `y_length`.

## Guias de gráficos

- <span id="plot-functions-data-and-annotations"></span>[Funções e dados](charts/functions-and-data.md) aborda eixos, curvas, pontos e anotações.
- <span id="show-a-distribution"></span><span id="choose-a-plot"></span>[Distribuições](charts/distributions.md) aborda histogramas, estimativas de densidade e gráficos estatísticos.
- <span id="transition-from-a-flat-plot-to-3d"></span><span id="add-a-3d-surface"></span>[Gráficos 3D](charts/3d-plots.md) aborda trajetórias 3D, superfícies, campos de fluxo e campos vetoriais.
