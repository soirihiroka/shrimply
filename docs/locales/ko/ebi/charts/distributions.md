# 분포

```ebi-demo-open
type WeatherDay = {
    date: String, precipitation: Number, temp_max: Number,
    temp_min: Number, wind: Number, weather: String
}
let url = "https://raw.githubusercontent.com/vega/vega/main/docs/data/seattle-weather.csv"
let days = read<List<WeatherDay>>(url)
let highs = days.map(fn (day: WeatherDay): Number { return day.temp_max })
let bins = reflect(18)
let bandwidth = reflect(2)
let xs = LinearScale(domain=[-5, 40], range=[-180pt, 180pt])
let ys = LinearScale(domain=[0, 0.08], range=[80pt, -80pt])
let bars = <Histogram values={highs} bins={bins} normalization="density" x_scale={xs} y_scale={ys} fill="blue4"/>
let estimate = <DensityPlot values={highs} bandwidth={bandwidth} x_scale={xs} y_scale={ys} fill="orange3" shade={false}/>
let ax = NumberPlane(x_range=[-5, 40, 5], y_range=[0, 0.08, 0.02], x_length=360pt, y_length=160pt)
<Plot axes={ax} edge_axes={true} font_size={10pt}>
    {bars}
    {estimate}
</Plot>
<Text text="Density" position={[-180pt, -98pt]} font_size={12pt}/>
<Text text="Daily high (°C)" position={[0pt, 104pt]} font_size={12pt}/>
estimate.create(duration=1s)
wait(500ms)
estimate.uncreate(duration=1s)
```

[데이터셋 출처](https://vega.github.io/vega-datasets/datasets/seattle_weather/).

## 통계 플롯 선택

`LinearScale`은 데이터 `domain`(또는 `DataRange(values)`)을 포인트 `range`로
매핑합니다.

| 요소 | 표시 내용 |
| --- | --- |
| `Histogram`, `DensityPlot`, `NormalCurve`, `ECDFPlot` | 구간별 빈도/밀도, 커널 밀도, 정규 분포 곡선 또는 경험적 누적분포함수(ECDF). |
| `BoxPlot`, `BoxSummary(values)`, `ViolinPlot` | 사분위수 또는 대칭 밀도(`width`, `bandwidth`, `vertical=false`). |
| `Scatter`, `LinePlot`, `StemPlot` | 점, 연결선(`interpolation="step" | "step_before" | "step_mid"`) 또는 줄기 플롯. |
| `AreaPlot`, `BandPlot`, `ErrorBarPlot` | 기준선까지의 영역, `[low, high]` 대역 또는 `{x, low, high}` 오차 막대(`cap_size=0pt`로 끝단 숨김). |
| `BarChart`, `StackedAreaPlot`, `PieChart` | 범주 막대, 누적 시리즈, 파이 또는 도넛 차트(`0 < inner_radius < radius`). |
| `Axis`, `Grid`, `Legend` | 독립형 눈금자, 격자선 및 범례. |

## 관련 시리즈 비교

```ebi-scene
../scenes/series.ebi
```

- `BarChart`는 리스트 또는 시리즈 행의 행렬을 허용합니다(`stacked=true`는 양수와
  음수를 따로 누적하며, `horizontal=true`는 `x_range`를 사용합니다).
- `StackedAreaPlot`은 공유 오름차순 `x` 리스트 위에 음이 아닌 행을 누적합니다.
- `PieChart`는 음이 아닌 비율을 렌더링하며, 도넛 차트를 만들려면 `inner_radius`를
  설정하세요.
