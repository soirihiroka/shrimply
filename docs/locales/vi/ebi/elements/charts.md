# Biểu đồ

Bắt đầu với `Axes()` cho một đồ thị hoặc `NumberPlane()` cho một hệ lưới tọa độ. Cùng một hệ
tọa độ đó dùng để đặt đường cong, điểm đánh dấu, đường gióng và nhãn. Tất cả các thành phần
trực quan đó đều là phần tử Ebi mà bạn có thể sắp đặt và tạo hoạt ảnh.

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

Thay đổi **Amplitude** để thấy đường cong và điểm đánh dấu chuyển động cùng nhau. Chúng lấy
tọa độ từ cùng một tín hiệu. Di chuyển
`Plot` sẽ di chuyển hệ trục và toàn bộ các phần tử con của nó cùng lúc. Mỗi chuỗi dữ liệu cũng
có thể được gắn và tạo hoạt ảnh như một phần tử độc lập. Một đồ thị sử dụng phạm vi
trục x trừ khi bạn cung cấp `x_range` riêng. Đối với hệ trục, giá trị phạm vi thứ ba
là bước chia vạch (tick). Trong phạm vi lấy mẫu của đồ thị, giá trị đó điều khiển bước
lấy mẫu. Các độ dài Ebi như `320pt` thiết lập `x_length` và `y_length`.

## Hướng dẫn biểu đồ

- <span id="plot-functions-data-and-annotations"></span>[Hàm số và dữ liệu](charts/functions-and-data.md) trình bày về hệ trục, đường cong, điểm dữ liệu và chú thích.
- <span id="show-a-distribution"></span><span id="choose-a-plot"></span>[Phân phối](charts/distributions.md) trình bày về biểu đồ tần suất, ước lượng mật độ và các biểu đồ thống kê.
- <span id="transition-from-a-flat-plot-to-3d"></span><span id="add-a-3d-surface"></span>[Biểu đồ 3D](charts/3d-plots.md) trình bày về quỹ đạo 3D, bề mặt, trường dòng chảy và trường vector.
