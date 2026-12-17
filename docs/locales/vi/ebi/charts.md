# Biểu đồ

Xây dựng hệ tọa độ với `Axes()` hoặc `NumberPlane()`, sau đó gắn đường cong,
biểu đồ phân tán, phân phối, bản đồ nhiệt hoặc bề mặt 3D như các phần tử Ebi.

```ebi-demo-open
let ax = NumberPlane(x_range=[-6, 6, 2], y_range=[-2, 2, 1])
let amplitude = reflect(1)
fn wave(x: Number, phase: Number): Number {
    return amplitude * sin(x + phase)
}
mut phase = 0
<Plot axes={ax}>
    {ax.plot(wave, parameter=phase, fill=Color("blue2"))}
    {ax.scatter([[0, wave(0, phase)]], radius=4pt, fill=Color("orange3"))}
</Plot>
animate(phase, to=TAU, duration=3s, ease="linear")
```

Trong các khoảng `[min, max, step]`, `step` đặt khoảng cách vạch chia trên trục
và bước lấy mẫu cho các hàm được vẽ. `x_length` và `y_length` nhận giá trị độ
dài như `320pt`.

## Thang đo dùng chung, danh mục và ngày tháng

Dùng chung các thực thể `LinearScale`, `CategoryScale` hoặc `DateTimeScale` giữa
nhiều khung biểu đồ để các giá trị thẳng hàng, kết hợp `Grid(spans=...)` và một
`Axis` dùng chung:

```ebi-scene
scenes/scales.ebi
```

- `scale_input(scale, text)` chuyển đổi chuỗi danh mục hoặc dấu thời gian sang
  tọa độ dữ liệu số; `scale_value(scale, value)` ánh xạ giá trị dữ liệu sang vị
  trí theo điểm.
- `CategoryScale(domain=["North", "South"], range=[-72pt, 72pt])` căn giữa các
  danh mục trong những dải bằng nhau bắt đầu từ `0`.
- `DateTimeScale` chấp nhận ngày `YYYY-MM-DD` hoặc dấu thời gian RFC 3339 theo
  UTC; định dạng vạch chia trên `Axis` bằng `format="%Y-%m-%d"` hoặc
  `"%H:%M:%S%.3f"`.

## Bản đồ nhiệt và đường đồng mức

`Heatmap`, `ContourPlot`, `Histogram2D` và `Hexbin` ánh xạ dữ liệu 2D thông qua
`ColorScale` (`palette`: `"viridis"`, `"plasma"`, `"inferno"`, `"magma"`,
`"turbo"`, `"coolwarm"` hoặc `"gray"`; `normalization`: `"linear"` hoặc `"log"`)
và `ColorBar` tùy chọn (`color_value(scale, value)` lấy mẫu màu trực tiếp):

```ebi-scene
scenes/heatmap.ebi
```

| Biểu đồ | Dữ liệu đầu vào |
| --- | --- |
| `Heatmap` | Ma trận chữ nhật gồm các hàng số (một giá trị mỗi ô). |
| `ContourPlot` | Lưới mẫu từ 2×2 trở lên với `levels` tăng dần (`filled=true` tô màu các dải). |
| `Histogram2D` | Các bản ghi `{x, y}` được gom nhóm theo `bins=[columns, rows]`. |
| `Hexbin` | Các bản ghi `{x, y}` được gom nhóm trên hai lưới lục giác lệch nhau. |

## Hướng dẫn biểu đồ

- <span id="plot-functions-data-and-annotations"></span>[Hàm số và Dữ liệu](charts/functions-and-data.md): trục 2D, đường cong, lưới biến dạng, biểu đồ nhiều đường và tín hiệu trực tiếp.
- <span id="show-a-distribution"></span><span id="choose-a-plot"></span>[Phân phối và Chuỗi dữ liệu](charts/distributions.md): biểu đồ tần suất, ước lượng mật độ, biểu đồ hộp/violin và biểu đồ đa chuỗi.
- <span id="transition-from-a-flat-plot-to-3d"></span><span id="add-a-3d-surface"></span>[Biểu đồ 3D và Trường](charts/3d-plots.md): `ThreeDAxes`, bề mặt, đường dòng và trường vector.
