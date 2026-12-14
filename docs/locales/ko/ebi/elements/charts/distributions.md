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

막대는 2012년부터 2015년까지 시애틀의 일일 최고 기온 1,461건을 그룹화하여 보여줍니다.
**Bins**를 조절해 그룹 구간을 변경하거나, **Bandwidth**를 조절해 주황색 밀도 곡선이
관측값을 얼마나 부드럽게 평활화하는지 변경해 보세요. [Vega Datasets의 NOAA 데이터](https://vega.github.io/vega-datasets/datasets/seattle_weather/)

## 플롯 선택

| 사용 | 표시 내용 |
| --- | --- |
| `Scatter`, `LinePlot` | 개별 점 또는 연결된 계열입니다. |
| `AreaPlot`, `BandPlot` | 계열 아래 영역 또는 `low`와 `high` 값 사이의 영역입니다. |
| `BoxPlot`, `BoxSummary(values)` | 사분위수로 요약된 분포입니다. |
| `Histogram`, `DensityPlot`, `NormalCurve`, `ECDFPlot` | 구간(bin), 평활화된 추정치, 정규 분포 모델 또는 누적 관측값입니다. |
| `Axis`, `Grid`, `Legend` | 눈금, 격자선, 범례입니다. |

`LinearScale`은 데이터의 `domain`을 좌표 `range`에 매핑합니다. 데이터에서 도메인을
얻으려면 `DataRange(values)`를 사용하세요. 리스트를 직접 전달하거나, [DataFrame과 SQL](../../types/dataframes-and-sql.md)으로
레코드를 변환한 뒤 `.to_list()`를 호출하세요.
