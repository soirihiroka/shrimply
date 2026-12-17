# 함수와 데이터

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

`read<List<T>>(path)`는 상대 경로나 URL에서 CSV, JSON 또는 YAML 레코드를
불러옵니다. ([데이터셋 출처](https://vega.github.io/vega-datasets/datasets/seattle_weather/).)

## 축과 2D 플롯

| 구문 | 그리는 요소 |
| --- | --- |
| `Axes`, `NumberPlane`, `PolarPlane`, `ComplexPlane` | 직교 좌표축, 좌표 격자, 극좌표 안내선 또는 복소평면(`[real, imag]`). `Plot` 외부에 마운트할 때는 `.frame()`을 호출하세요. |
| `NumberLine`, `UnitInterval` | 단일 수평축. |
| `ax.plot(f)`, `ax.plot_parametric_curve(f)`, `ax.plot_polar_graph(f)` | `y = f(x)`, `[x, y] = f(t)` 또는 라디안 단위의 극좌표 `r = f(theta)`(`0..1` 범위의 `progress`와 `span`으로 매개변수/극곡선을 부분 렌더링). |
| `ax.plot_implicit_curve(f, level=0)` | 음함수 곡선 `f(x, y) = level`. |
| `ax.plot_line_graph(points)`, `ax.scatter(points)`, `ax.bar(points)`, `BarChart(values)` | `[x, y]` 쌍으로 이루어진 폴리라인, 산점 또는 막대. |
| `ax.get_area(f)`, `ax.get_riemann_rectangles(f)` | 축까지 또는 `bounded_function`까지의 면적. |
| `ax.plot_derivative_graph(f)`, `ax.plot_antiderivative_graph(f)`, `ax.get_secant_slope_group(f, x=1)` | 도함수, 하한에서의 적분 또는 할선 기울기 삼각형. |
| `ax.get_lines_to_point(point)`, `ax.get_graph_label(f, text="f", x=1)`, `ax.get_axis_labels()` | 좌표 안내선과 레이블. |
| `ax.get_vector(point)`, `ax.vector_field(f)`, `ax.streamlines(f)` | 원점에서의 벡터, 2D 화살표장 또는 2D 유선. |

- `ax.c2p([x, y])`와 `ax.p2c([px, py])`는 데이터 좌표와 캔버스 포인트 간을 변환합니다.
- 로그 축(양수 범위)에는 `x_log_base` 또는 `y_log_base`를 설정하고, `Plot`의 왼쪽과 아래쪽 가장자리에 눈금자를 배치하려면 `edge_axes=true`를 설정하세요.

## 변형 가능한 격자와 경로

`ax.deform_grid(f)`와 `ax.deform_path(f, points=..., closed=true)`는
`progress`가 `0`에서 `1`로 이동할 때 `f([x, y]) -> [x2, y2]`에 따라 격자선이나
폴리라인을 변형합니다(급격한 곡률에는 `samples=32`처럼 값을 높이세요).

```ebi-scene
../scenes/deform.ebi
```

## 여러 트레이스 비교

`ax.plot_line_collection(lines, colors=..., y_offset=...)`은 선택적 수직 간격을
두고 여러 `[x, y]` 트레이스를 그립니다. `ax.scatter`는 점별 `colors`와 `radii`
리스트(또는 단일 `fill`과 `radius`)를 허용합니다.

```ebi-scene
../scenes/dense.ebi
```

## 데이터 애니메이션

`points`, `level`, `dx`, `x`, `bandwidth`에 시그널을 전달하거나(`bins`와
`samples` 같은 개수 값은 정수로 유지),
`sig ax = Axes(x_range=[-extent, extent])`를 바인딩해 축과 시리즈를 함께
확대/축소하세요. 샘플링 함수에서는 `parameter=value`를 전달하여 라이브 후행
`Number` 인수를 콜백으로 넘길 수 있습니다.

```ebi-scene
../scenes/live_contour.ebi
```
