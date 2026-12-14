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

観測データは1年ごとにフェードインします。各点は、2012年から2015年までのシアトルの1,461件の気象観測データから日ごとの最低気温と最高気温を組み合わせたものです。[Vega Datasets経由のNOAAデータ](https://vega.github.io/vega-datasets/datasets/seattle_weather/)

`read<List<WeatherDay>>` はプロジェクトからの相対パスまたはHTTP(S) URLを受け付けます。EbiはURLのパス拡張子を使ってデータ形式を選択します。容量制限付きのインメモリキャッシュにより、ホットリロード間でもダウンロード結果が再利用されます。セッションを再起動すると再取得されます。
ブラウザー上では、サーバーが異なるオリジンにある場合、クロスオリジンでのフェッチを許可している必要があります。

| 使用するもの | 描画するもの |
| --- | --- |
| `Axes`, `NumberPlane`, `PolarPlane`, `ComplexPlane` | 直交座標軸、長方形グリッド、極座標ガイド、または複素数平面。表示するには `frame()` を呼び出します。 |
| `NumberLine`, `UnitInterval` | ラベル付きの単一の水平軸。 |
| `ax.plot(f)`, `ax.plot_parametric_curve(f)`, `ax.plot_polar_graph(f)` | 関数、`[x, y]` を返す関数、またはラジアン単位の角度の関数としての半径。 |
| `ax.plot_implicit_curve(f)` | `x*x + y*y - 1 = 0` などの等位集合（デフォルトは `level=0`）。 |
| `ax.plot_line_graph(points)`, `ax.scatter(points)`, `ax.bar(points)`, `BarChart(values)` | 折れ線、マーカー、または棒グラフ。各座標ペアは `[x, y]` です。 |
| `ax.get_area(f)`, `ax.get_riemann_rectangles(f)` | 軸まで、または `bounded_function` までの面積。 |
| `ax.plot_derivative_graph(f)`, `ax.plot_antiderivative_graph(f)`, `ax.get_secant_slope_group(f, x=1)` | 導関数、下限端点からの積分、または垂直変化量と水平変化量を含む割線。 |
| `ax.get_lines_to_point(point)`, `ax.get_graph_label(f, text="f", x=1)`, `ax.get_axis_labels()` | ガイド線と注釈。 |
| `ax.get_vector(point)`, `ax.vector_field(f)`, `ax.streamlines(f)` | 原点からの矢印、ベクトル場からサンプリングした矢印、またはその場を通る流線（軌跡）。 |

データからEbi要素を配置するには `ax.c2p([x, y])` を使用します。逆変換には `ax.p2c([x, y])` を使用します。対数軸にする場合は `x_log_base` または `y_log_base` を設定し、範囲の端点には正の値を使用してください。複素数平面では `[real, imaginary]` を渡します。

`Plot` に `edge_axes=true` を設定すると、目盛り線と目盛りラベルが左端と下端に沿って配置されます。グリッドはデータ系列の背後に描画されます。

データを動かすには、`ax.plot_line_graph` または `ax.scatter` の `points` にシグナルを渡します。関数プロットの場合は、[波の例](../charts.md)のように `parameter=` を使ってコールバックに2つ目の `Number` を渡します。サンプリングされた曲線や等高線は、構築時に計算された点を保持します。生成された要素の位置、回転、スケール、または不透明度をアニメーション化できます。
