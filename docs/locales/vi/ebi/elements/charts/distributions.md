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

Các cột gom nhóm 1.461 mức nhiệt độ cao nhất hằng ngày tại Seattle từ năm 2012 đến hết
năm 2015. Điều chỉnh **Bins** để thay đổi số nhóm hoặc **Bandwidth** để thay đổi mức độ
làm mượt của đường cong mật độ màu cam đối với các quan sát. [Dữ liệu NOAA qua Vega Datasets](https://vega.github.io/vega-datasets/datasets/seattle_weather/)

## Chọn loại biểu đồ

| Dùng | Để hiển thị |
| --- | --- |
| `Scatter`, `LinePlot` | Các điểm riêng lẻ hoặc một chuỗi được nối liền. |
| `AreaPlot`, `BandPlot` | Vùng diện tích bên dưới một chuỗi hoặc giữa giá trị `low` và `high` của nó. |
| `BoxPlot`, `BoxSummary(values)` | Một phân phối được tóm tắt bằng các tứ phân vị. |
| `Histogram`, `DensityPlot`, `NormalCurve`, `ECDFPlot` | Các khoảng chia tần suất, ước lượng mật độ làm mượt, mô hình phân phối chuẩn, hoặc các quan sát tích lũy. |
| `Axis`, `Grid`, `Legend` | Các vạch chia, đường lưới và nhãn chú giải. |

`LinearScale` ánh xạ một miền dữ liệu `domain` sang một phạm vi tọa độ `range`. Dùng `DataRange(values)` để lấy miền giá trị trực tiếp từ dữ liệu. Truyền trực tiếp danh sách, hoặc biến đổi bản ghi bằng [DataFrame và SQL](../../types/dataframes-and-sql.md) rồi gọi `.to_list()`.
