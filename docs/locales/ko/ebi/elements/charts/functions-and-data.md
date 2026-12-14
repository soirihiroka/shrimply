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

관측 데이터는 한 해씩 차례로 페이드인됩니다. 각 점은 2012년부터 2015년까지 시애틀의 1,461개 기상 관측치 중 하루의 최저 기온과 최고 기온을 쌍으로 나타냅니다. [Vega Datasets의 NOAA 데이터](https://vega.github.io/vega-datasets/datasets/seattle_weather/)

`read<List<WeatherDay>>`는 프로젝트 기준 상대 경로나 HTTP(S) URL을 받습니다. Ebi는 URL 경로의 확장자를 보고 데이터 형식을 선택합니다. 크기가 제한된 인메모리 캐시가 핫 리로드 전반에 걸쳐 다운로드 결과를 재사용합니다. 세션을 다시 시작하면 데이터를 새로 가져옵니다.
브라우저에서 다른 출처(origin)에 있는 서버를 사용할 때는 서버가 교차 출처 요청을 허용해야 합니다.

| 사용 | 그리는 대상 |
| --- | --- |
| `Axes`, `NumberPlane`, `PolarPlane`, `ComplexPlane` | 직교 좌표축, 사각 격자, 극좌표 안내선 또는 복소평면을 그립니다. 표시하려면 `frame()`을 호출하세요. |
| `NumberLine`, `UnitInterval` | 레이블이 붙은 단일 수평축을 그립니다. |
| `ax.plot(f)`, `ax.plot_parametric_curve(f)`, `ax.plot_polar_graph(f)` | 일반 함수, `[x, y]`를 반환하는 매개변수 함수, 또는 라디안 각도에 따른 반지름 함수를 그립니다. |
| `ax.plot_implicit_curve(f)` | `x*x + y*y - 1 = 0`과 같은 등위 집합을 그립니다. 기본값은 `level=0`입니다. |
| `ax.plot_line_graph(points)`, `ax.scatter(points)`, `ax.bar(points)`, `BarChart(values)` | 꺾은선, 마커 또는 막대를 그립니다. 각 좌표 쌍은 `[x, y]`입니다. |
| `ax.get_area(f)`, `ax.get_riemann_rectangles(f)` | 축 또는 `bounded_function`까지의 영역을 그립니다. |
| `ax.plot_derivative_graph(f)`, `ax.plot_antiderivative_graph(f)`, `ax.get_secant_slope_group(f, x=1)` | 도함수, 범위 하한에서 시작한 적분 함수, 또는 수직 변화량과 수평 변화량이 포함된 할선을 그립니다. |
| `ax.get_lines_to_point(point)`, `ax.get_graph_label(f, text="f", x=1)`, `ax.get_axis_labels()` | 안내선과 주석을 그립니다. |
| `ax.get_vector(point)`, `ax.vector_field(f)`, `ax.streamlines(f)` | 원점에서 시작하는 화살표, 벡터장에서 샘플링한 화살표, 또는 해당 벡터장을 따라가는 유선을 그립니다. |

데이터 좌표를 기준으로 Ebi 요소를 배치하려면 `ax.c2p([x, y])`를 사용하고, 역변환에는 `ax.p2c([x, y])`를 사용하세요. 로그 축을 사용하려면 `x_log_base` 또는 `y_log_base`를 설정하고 범위 양 끝값에 양수를 지정하세요. 복소평면에서는 `[real, imaginary]`를 전달하세요.

`Plot`에 `edge_axes=true`를 설정하면 눈금자와 눈금 레이블이 왼쪽과 아래쪽 가장자리에 배치됩니다. 격자는 데이터 계열 뒤쪽에 그려집니다.

데이터를 움직이려면 `ax.plot_line_graph` 또는 `ax.scatter`의 `points`에 시그널을 전달하세요. 함수 플롯의 경우 [파동 예제](../charts.md)처럼 `parameter=`를 사용해 콜백에 두 번째 `Number`를 전달할 수 있습니다. 샘플링된 곡선과 등고선은 생성 시 계산된 점들을 유지합니다. 결과 요소의 위치, 회전, 크기 배율 또는 불투명도는 애니메이션할 수 있습니다.
