# Hàm số và Dữ liệu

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

`read<List<T>>(path)` tải các bản ghi CSV, JSON hoặc YAML từ đường dẫn tương đối
hoặc URL. ([Nguồn bộ dữ liệu](https://vega.github.io/vega-datasets/datasets/seattle_weather/).)

## Trục và biểu đồ 2D

| Thành phần | Vẽ gì |
| --- | --- |
| `Axes`, `NumberPlane`, `PolarPlane`, `ComplexPlane` | Trục Descartes, lưới tọa độ, đường gióng cực hoặc mặt phẳng phức (`[real, imag]`). Gọi `.frame()` khi gắn bên ngoài `Plot`. |
| `NumberLine`, `UnitInterval` | Một trục ngang duy nhất. |
| `ax.plot(f)`, `ax.plot_parametric_curve(f)`, `ax.plot_polar_graph(f)` | `y = f(x)`, `[x, y] = f(t)` hoặc tọa độ cực `r = f(theta)` theo radian (`progress` và `span` trong `0..1` vẽ một phần đường cong tham số/cực). |
| `ax.plot_implicit_curve(f, level=0)` | Đường cong ẩn `f(x, y) = level`. |
| `ax.plot_line_graph(points)`, `ax.scatter(points)`, `ax.bar(points)`, `BarChart(values)` | Đường gấp khúc, điểm phân tán hoặc cột từ các cặp `[x, y]`. |
| `ax.get_area(f)`, `ax.get_riemann_rectangles(f)` | Diện tích tới trục hoặc tới `bounded_function`. |
| `ax.plot_derivative_graph(f)`, `ax.plot_antiderivative_graph(f)`, `ax.get_secant_slope_group(f, x=1)` | Đạo hàm, tích phân từ cận dưới hoặc tam giác độ dốc cát tuyến. |
| `ax.get_lines_to_point(point)`, `ax.get_graph_label(f, text="f", x=1)`, `ax.get_axis_labels()` | Đường gióng tọa độ và nhãn. |
| `ax.get_vector(point)`, `ax.vector_field(f)`, `ax.streamlines(f)` | Vector từ gốc tọa độ, trường mũi tên 2D hoặc đường dòng 2D. |

- `ax.c2p([x, y])` và `ax.p2c([px, py])` chuyển đổi giữa tọa độ dữ liệu và điểm trên khung vẽ.
- Đặt `x_log_base` hoặc `y_log_base` cho trục logarit (khoảng dương), và `edge_axes=true` trên `Plot` để đặt thước đo dọc theo cạnh trái và cạnh dưới.

## Lưới và đường dẫn biến dạng

`ax.deform_grid(f)` và `ax.deform_path(f, points=..., closed=true)` uốn cong các
đường lưới hoặc đường gấp khúc theo `f([x, y]) -> [x2, y2]` khi `progress` di
chuyển từ `0` đến `1` (tăng `samples=32` cho các đoạn cong gắt hơn):

```ebi-scene
../scenes/deform.ebi
```

## So sánh nhiều đường dữ liệu

`ax.plot_line_collection(lines, colors=..., y_offset=...)` vẽ nhiều đường
`[x, y]` với khoảng tách dọc tùy chọn. `ax.scatter` chấp nhận danh sách `colors`
và `radii` cho từng điểm (hoặc một giá trị `fill` và `radius` duy nhất):

```ebi-scene
../scenes/dense.ebi
```

## Tạo hoạt ảnh cho dữ liệu

Truyền tín hiệu vào `points`, `level`, `dx`, `x` hoặc `bandwidth` (giữ các số
đếm như `bins` và `samples` ở dạng số nguyên), hoặc ràng buộc
`sig ax = Axes(x_range=[-extent, extent])` để thu phóng đồng thời cả trục và
chuỗi dữ liệu. Với các hàm lấy mẫu, truyền `parameter=value` để chuyển tiếp một
đối số `Number` trực tiếp ở cuối vào hàm gọi lại:

```ebi-scene
../scenes/live_contour.ebi
```
