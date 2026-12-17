# Gráficos

Construa sistemas de coordenadas com `Axes()` ou `NumberPlane()`, depois monte
curvas, gráficos de dispersão, distribuições, mapas de calor ou superfícies 3D
como elementos do Ebi.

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

Em intervalos `[min, max, step]`, `step` define o espaçamento das marcações nos
eixos e o passo de amostragem das funções traçadas. `x_length` e `y_length`
recebem comprimentos como `320pt`.

## Escalas compartilhadas, categorias e datas

Compartilhe instâncias de `LinearScale`, `CategoryScale` ou `DateTimeScale`
entre painéis para alinhar os valores, usando `Grid(spans=...)` e um `Axis`
compartilhado:

```ebi-scene
scenes/scales.ebi
```

- `scale_input(scale, text)` converte textos de categorias ou carimbos de data e
  hora em coordenadas numéricas de dados; `scale_value(scale, value)` mapeia
  valores de dados para posições em pontos.
- `CategoryScale(domain=["North", "South"], range=[-72pt, 72pt])` centraliza as
  categorias em faixas iguais começando em `0`.
- `DateTimeScale` aceita datas `YYYY-MM-DD` ou carimbos RFC 3339 em UTC;
  formate as marcações em `Axis` com `format="%Y-%m-%d"` ou `"%H:%M:%S%.3f"`.

## Mapas de calor e contornos

`Heatmap`, `ContourPlot`, `Histogram2D` e `Hexbin` mapeiam dados 2D por meio de
uma `ColorScale` (`palette`: `"viridis"`, `"plasma"`, `"inferno"`, `"magma"`,
`"turbo"`, `"coolwarm"` ou `"gray"`; `normalization`: `"linear"` ou `"log"`) e
uma `ColorBar` opcional (`color_value(scale, value)` obtém uma cor diretamente):

```ebi-scene
scenes/heatmap.ebi
```

| Gráfico | Dados de entrada |
| --- | --- |
| `Heatmap` | Matriz retangular de linhas numéricas (um valor por célula). |
| `ContourPlot` | Grade de amostras 2×2+ com `levels` crescentes (`filled=true` preenche as faixas). |
| `Histogram2D` | Registros `{x, y}` agrupados em `bins=[columns, rows]`. |
| `Hexbin` | Registros `{x, y}` agrupados sobre duas grades hexagonais deslocadas. |

## Guias de gráficos

- <span id="plot-functions-data-and-annotations"></span>[Funções e dados](charts/functions-and-data.md): eixos 2D, curvas, grades deformáveis, gráficos com vários traços e sinais ao vivo.
- <span id="show-a-distribution"></span><span id="choose-a-plot"></span>[Distribuições e séries](charts/distributions.md): histogramas, estimativas de densidade, gráficos de caixa/violino e gráficos multissérie.
- <span id="transition-from-a-flat-plot-to-3d"></span><span id="add-a-3d-surface"></span>[Gráficos 3D e campos](charts/3d-plots.md): `ThreeDAxes`, superfícies, linhas de corrente e campos vetoriais.
