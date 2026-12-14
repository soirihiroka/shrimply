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

Các quan sát hiện dần lên theo từng năm một. Mỗi chấm ghép cặp nhiệt độ thấp nhất
và cao nhất trong ngày từ một trong 1.461 quan sát thời tiết của Seattle giai đoạn 2012 đến
2015. [Dữ liệu NOAA qua Vega Datasets](https://vega.github.io/vega-datasets/datasets/seattle_weather/)

`read<List<WeatherDay>>` chấp nhận đường dẫn tương đối theo dự án hoặc URL HTTP(S).
Ebi dựa vào phần mở rộng đường dẫn của URL để chọn định dạng dữ liệu. Một bộ nhớ đệm
giới hạn trong RAM tái sử dụng dữ liệu đã tải qua các lần tải lại nóng (hot reload). Khởi động lại phiên
sẽ tải lại dữ liệu.
Trên trình duyệt, máy chủ phải cho phép yêu cầu tải liên nguồn (cross-origin) khi nằm trên một
nguồn khác.

| Dùng | Để vẽ |
| --- | --- |
| `Axes`, `NumberPlane`, `PolarPlane`, `ComplexPlane` | Hệ trục Descartes, lưới chữ nhật, đường gióng cực hoặc mặt phẳng phức. Gọi `frame()` để hiển thị. |
| `NumberLine`, `UnitInterval` | Một trục ngang đơn có nhãn. |
| `ax.plot(f)`, `ax.plot_parametric_curve(f)`, `ax.plot_polar_graph(f)` | Một hàm số, một hàm trả về `[x, y]`, hoặc bán kính theo hàm của góc tính bằng radian. |
| `ax.plot_implicit_curve(f)` | Một tập mức như `x*x + y*y - 1 = 0`, với `level=0` theo mặc định. |
| `ax.plot_line_graph(points)`, `ax.scatter(points)`, `ax.bar(points)`, `BarChart(values)` | Đường nối, điểm đánh dấu hoặc cột. Mỗi cặp tọa độ là `[x, y]`. |
| `ax.get_area(f)`, `ax.get_riemann_rectangles(f)` | Diện tích tới trục tọa độ hoặc tới `bounded_function`. |
| `ax.plot_derivative_graph(f)`, `ax.plot_antiderivative_graph(f)`, `ax.get_secant_slope_group(f, x=1)` | Đạo hàm, nguyên hàm tính từ đầu mút dưới của phạm vi, hoặc cát tuyến kèm độ tăng dọc và ngang. |
| `ax.get_lines_to_point(point)`, `ax.get_graph_label(f, text="f", x=1)`, `ax.get_axis_labels()` | Đường gióng và chú thích. |
| `ax.get_vector(point)`, `ax.vector_field(f)`, `ax.streamlines(f)` | Mũi tên từ gốc tọa độ, các mũi tên lấy mẫu từ một trường vector, hoặc quỹ đạo đi qua trường đó. |

Dùng `ax.c2p([x, y])` để định vị một phần tử Ebi từ dữ liệu. Dùng
`ax.p2c([x, y])` cho phép biến đổi ngược. Đối với trục logarit, đặt
`x_log_base` hoặc `y_log_base` và dùng các đầu mút phạm vi dương. Trên mặt phẳng
phức, truyền `[real, imaginary]`.

Đặt `edge_axes=true` trên `Plot` để đặt thước đo và nhãn vạch chia dọc theo
cạnh trái và cạnh dưới. Lưới tọa độ được vẽ phía sau các chuỗi dữ liệu.

Truyền một tín hiệu vào `points` trên `ax.plot_line_graph` hoặc `ax.scatter` để làm chuyển động dữ liệu. Đối với đồ thị hàm số, truyền một tham số `Number` thứ hai vào hàm gọi lại với `parameter=` như trong [ví dụ sóng](../charts.md). Các đường cong và đường đồng mức đã lấy mẫu giữ nguyên các điểm được tính tại thời điểm khởi tạo. Bạn có thể tạo hoạt ảnh cho vị trí, góc xoay, tỷ lệ phóng đại hoặc độ mờ đục của phần tử kết quả.
