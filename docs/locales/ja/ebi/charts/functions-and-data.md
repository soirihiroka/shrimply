# 関数とデータ

```ebi-demo-open
type WeatherDay = {
    date: String, precipitation: Number, temp_max: Number,
    temp_min: Number, wind: Number, weather: String
}
let url = "https://raw.githubusercontent.com/vega/vega/main/docs/data/seattle-weather.csv"
let days = read<List<WeatherDay>>(url)
let ax = NumberPlane(x_range=[-10, 20, 5], y_range=[-5, 40, 5], x_length=330pt, y_length=200pt)
let dates = days.map(fn (day: WeatherDay): String { return day.date })
let points = days.map(fn (day: WeatherDay): List<Number, 2> {
    return [day.temp_min, day.temp_max]
})
let years = [2012, 2013, 2014, 2015].map(fn (year: Number): Element {
    let start = dates.bisect_left("{year}-01-01")
    let end = dates.bisect_left("{year + 1}-01-01")
    return ax.scatter(points.slice(start=start, end=end), radius=1.5pt, fill=Color("blue2"))
})
<Plot axes={ax} edge_axes={true}/>
<Text text="Daily high (°C)" position={[-165pt, -116pt]} font_size={12pt}/>
<Text text="Daily low (°C)" position={[0pt, 125pt]} font_size={12pt}/>
for observations in years {
    observations.fade_in(duration=500ms)
}
wait(1200ms)
years.fade_out(duration=500ms)
```

`read<List<T>>(path)` は、相対パスまたは URL から CSV、JSON、YAML レコードを読み込みます（[データセット出典](https://vega.github.io/vega-datasets/datasets/seattle_weather/)）。

## 軸と 2D プロット

| 構文 | 描画内容 |
| --- | --- |
| `Axes`, `NumberPlane`, `PolarPlane`, `ComplexPlane` | 直交座標軸、座標グリッド、極座標ガイド、複素数平面（`[real, imag]`）。`Plot` の外にマウントする場合は `.frame()` を呼び出します。 |
| `NumberLine`, `UnitInterval` | 単一の水平軸。 |
| `ax.plot(f)`, `ax.plot_parametric_curve(f)`, `ax.plot_polar_graph(f)` | `y = f(x)`、`[x, y] = f(t)`、またはラジアン単位の極座標 `r = f(theta)`（`0..1` の `progress` と `span` でパラメトリック曲線・極座標曲線を部分描画）。 |
| `ax.plot_implicit_curve(f, level=0)` | 陰関数曲線 `f(x, y) = level`。 |
| `ax.plot_line_graph(points)`, `ax.scatter(points)`, `ax.bar(points)`, `BarChart(values)` | `[x, y]` ペアからの折れ線、散布点、棒グラフ。 |
| `ax.get_area(f)`, `ax.get_riemann_rectangles(f)` | 軸まで、または `bounded_function` までの面積。 |
| `ax.plot_derivative_graph(f)`, `ax.plot_antiderivative_graph(f)`, `ax.get_secant_slope_group(f, x=1)` | 導関数、下端からの積分、割線の傾き三角形。 |
| `ax.get_lines_to_point(point)`, `ax.get_graph_label(f, text="f", x=1)`, `ax.get_axis_labels()` | 座標ガイドとラベル。 |
| `ax.get_vector(point)`, `ax.vector_field(f)`, `ax.streamlines(f)` | 原点からのベクトル、2D 矢印場、2D 流線。 |

- `ax.c2p([x, y])` と `ax.p2c([px, py])` はデータ座標とキャンバス上の点を相互変換します。
- 対数軸（正の範囲）には `x_log_base` または `y_log_base` を設定し、`Plot` の左端と下端に目盛りを配置するには `edge_axes=true` を設定します。

## 変形可能なグリッドとパス

`ax.deform_grid(f)` と `ax.deform_path(f, points=..., closed=true)` は、`progress` が `0` から `1` へ変化するのに合わせて、グリッド線や折れ線を `f([x, y]) -> [x2, y2]` で変形します（急な曲がりには `samples=32` などに増やしてください）。

```ebi-scene
../scenes/deform.ebi
```

## 複数のトレースを比較する

`ax.plot_line_collection(lines, colors=..., y_offset=...)` は、任意の垂直オフセット付きで複数の `[x, y]` トレースを描画します。`ax.scatter` は点ごとの `colors` と `radii` のリスト（または単一の `fill` と `radius`）を受け付けます。

```ebi-scene
../scenes/dense.ebi
```

## データをアニメーションする

`points`、`level`、`dx`、`x`、`bandwidth` にシグナルを渡すか（`bins` や `samples` のような個数は整数のままにします）、`sig ax = Axes(x_range=[-extent, extent])` のようにバインドして軸と系列を同時にズームできます。サンプリングされる関数では、`parameter=value` を渡すことでライブの末尾 `Number` 引数をコールバックへ転送できます。

```ebi-scene
../scenes/live_contour.ebi
```
