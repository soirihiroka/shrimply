# Phân phối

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

[Nguồn bộ dữ liệu](https://vega.github.io/vega-datasets/datasets/seattle_weather/).

## Chọn loại biểu đồ thống kê

`LinearScale` ánh xạ miền dữ liệu `domain` (hoặc `DataRange(values)`) sang
khoảng điểm `range`.

| Phần tử | Hiển thị |
| --- | --- |
| `Histogram`, `DensityPlot`, `NormalCurve`, `ECDFPlot` | Số đếm/mật độ theo nhóm, mật độ hạt nhân, đường cong chuẩn hoặc hàm phân phối tích lũy thực nghiệm (ECDF). |
| `BoxPlot`, `BoxSummary(values)`, `ViolinPlot` | Tứ phân vị hoặc mật độ đối xứng (`width`, `bandwidth`, `vertical=false`). |
| `Scatter`, `LinePlot`, `StemPlot` | Điểm, đường nối (`interpolation="step" | "step_before" | "step_mid"`) hoặc biểu đồ thân. |
| `AreaPlot`, `BandPlot`, `ErrorBarPlot` | Diện tích đến đường cơ sở, dải `[low, high]` hoặc thanh sai số `{x, low, high}` (`cap_size=0pt` ẩn đầu thanh). |
| `BarChart`, `StackedAreaPlot`, `PieChart` | Cột danh mục, chuỗi xếp chồng và biểu đồ tròn hoặc hình vành khuyên (`0 < inner_radius < radius`). |
| `Axis`, `Grid`, `Legend` | Thước đo độc lập, đường lưới và chú giải. |

## So sánh các chuỗi liên quan

```ebi-scene
../scenes/series.ebi
```

- `BarChart` chấp nhận một danh sách hoặc ma trận các hàng chuỗi (`stacked=true`
  xếp chồng riêng giá trị dương và âm; `horizontal=true` dùng `x_range`).
- `StackedAreaPlot` xếp chồng các hàng không âm trên một danh sách `x` tăng dần
  dùng chung.
- `PieChart` hiển thị các phần không âm; đặt `inner_radius` để tạo biểu đồ vành
  khuyên.
