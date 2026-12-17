# チャート

`Axes()` や `NumberPlane()` で座標系を構築し、曲線、散布図、分布、ヒートマップ、3D 曲面などを Ebi 要素としてマウントします。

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

`[min, max, step]` 形式の範囲では、`step` が軸の目盛り間隔およびプロット関数のサンプリング間隔を設定します。`x_length` と `y_length` には `320pt` のような長さの値を指定します。

## 共有スケール、カテゴリ、日付

`Grid(spans=...)` と共有 `Axis` を使って、複数のパネル間で `LinearScale`、`CategoryScale`、`DateTimeScale` のインスタンスを共有し、値を揃えることができます。

```ebi-scene
scenes/scales.ebi
```

- `scale_input(scale, text)` はカテゴリ文字列やタイムスタンプ文字列を数値のデータ座標に変換し、`scale_value(scale, value)` はデータ値をポイント位置へマッピングします。
- `CategoryScale(domain=["North", "South"], range=[-72pt, 72pt])` は、`0` から始まる等幅のバンドの中央に各カテゴリを配置します。
- `DateTimeScale` は `YYYY-MM-DD` 形式の日付または UTC の RFC 3339 タイムスタンプを受け付けます。`Axis` の目盛りは `format="%Y-%m-%d"` や `"%H:%M:%S%.3f"` で書式設定します。

## ヒートマップと等高線

`Heatmap`、`ContourPlot`、`Histogram2D`、`Hexbin` は、`ColorScale`（`palette`: `"viridis"`、`"plasma"`、`"inferno"`、`"magma"`、`"turbo"`、`"coolwarm"`、`"gray"`、`normalization`: `"linear"` または `"log"`）と任意の `ColorBar` を通じて 2D データをマッピングします（`color_value(scale, value)` で色を直接サンプリングできます）。

```ebi-scene
scenes/heatmap.ebi
```

| チャート | 入力データ |
| --- | --- |
| `Heatmap` | 数値行からなる長方形行列（1 セルにつき 1 値）。 |
| `ContourPlot` | 昇順の `levels` を持つ 2×2 以上のサンプルグリッド（`filled=true` で帯域を塗りつぶし）。 |
| `Histogram2D` | `bins=[columns, rows]` にビニングされる `{x, y}` レコード。 |
| `Hexbin` | 2 重オフセット六角形グリッドにビニングされる `{x, y}` レコード。 |

## チャートガイド

- <span id="plot-functions-data-and-annotations"></span>[関数とデータ](charts/functions-and-data.md): 2D 軸、曲線、変形可能なグリッド、複数トレースのプロット、ライブシグナル。
- <span id="show-a-distribution"></span><span id="choose-a-plot"></span>[分布と系列](charts/distributions.md): ヒストグラム、密度推定、箱ひげ図／バイオリンプロット、複数系列チャート。
- <span id="transition-from-a-flat-plot-to-3d"></span><span id="add-a-3d-surface"></span>[3D プロットと場](charts/3d-plots.md): `ThreeDAxes`、曲面、流線、ベクトル場。
