# Biểu đồ 3D

```ebi-demo-open
let ax = ThreeDAxes(x_range=[-3, 3, 1], y_range=[-3, 3, 1], z_range=[-2, 2, 1])
fn trajectory(t: Number): List<Number, 3> {
    return [t, 2 * sin(t), 1.5 * cos(2 * t)]
}
let trace = ax.plot_parametric_curve(trajectory, t_range=[-3, 3])
mut heading = -90deg
mut elevation = 90deg
mut depth = 0
sig camera = Camera3D(azimuth=heading, elevation=elevation)
<Scene3D camera={camera} depth={depth}>
    {ax.frame()}
    {trace}
</Scene3D>
<Animation flow="sequence">
    {wait(400ms)}
    <Animation flow="parallel">
        {animate(elevation, to=28deg, duration=1.8s, ease="smootherstep")}
        {animate(heading, to=-45deg, duration=1.8s, ease="smootherstep")}
        {animate(depth, to=1, duration=1.8s, ease="smootherstep")}
    </Animation>
    {animate(heading, to=180deg, duration=3s, ease="smootherstep")}
    <Animation flow="parallel">
        {animate(elevation, to=90deg, duration=2s, ease="smootherstep")}
        {animate(heading, to=270deg, duration=2s, ease="smootherstep")}
        {animate(depth, to=0, duration=2s, ease="smootherstep")}
    </Animation>
</Animation>
```

## Bề mặt và chuỗi dữ liệu

| Dùng | Để vẽ |
| --- | --- |
| `ax.plot_surface(f)`, `ax.plot_parametric_surface(f)` | Độ cao `z = f(x, y)` hoặc các điểm `[x, y, z]` do `f(u, v)` trả về. |
| `ax.plot_parametric_curve(f)`, `ax.plot_line_graph(points)`, `ax.scatter(points)` | Đường cong hoặc các điểm theo tọa độ dữ liệu 3D. |
| `SurfaceGrid`, `Wireframe`, `Path3D`, `Scatter3D`, `Arrow3D` | Hình học theo tọa độ thế giới, chẳng hạn `[20pt, 30pt, 0pt]`. |

Các chuỗi dữ liệu bên trong cùng một `Scene3D` dùng chung máy quay của nó. Tạo hoạt ảnh cho máy quay, `depth` hoặc
danh sách chuỗi bằng tín hiệu. Dùng `SurfaceGrid` cho bề mặt có các đỉnh cập nhật trực tiếp,
đặt `perspective=true` cho phép chiếu phối cảnh, và dùng
`project3d(point, camera, depth=depth)` để giữ một nhãn 2D thẳng đứng gắn với
một điểm 3D. Xem [Scene3D](../scene-3d.md) để biết về lưới và khối đặc.

`ax.c2p([x, y, z])` chuyển đổi tọa độ dữ liệu sang độ dài không gian thế giới và
`ax.p2c(point)` chuyển đổi ngược lại.

## Trường dòng chảy và đường dòng

`ax.streamline` tích phân một hàm gọi lại trường vector 3D từ một điểm hạt giống (`seed`), và
`ax.streamlines(f, seeds=...)` vẽ nhiều đường dòng dùng chung kiểu dáng. `dt`
đặt bước tích phân, `steps` đặt số bước, và `stride` điều khiển
những mẫu nào trở thành điểm neo của đường cong. `StreamlineFlash` tạo hoạt ảnh cho vệt sáng dọc theo một
đường dẫn từ tiến trình `0` đến `1` (`span=1` vẽ toàn bộ đường trước khi xóa dần),
và `point_on_path3d` lấy mẫu một vị trí thế giới dọc theo đường cong.

```ebi-demo-open
fn lorenz(x: Number, y: Number, z: Number): List<Number, 3> {
    return [10 * (y - x), x * (28 - z) - y, x * y - 8 * z / 3]
}

let ax = ThreeDAxes(x_range=[-32, 32, 8], y_range=[-40, 40, 10], z_range=[0, 52, 10],
    x_length=440pt, y_length=400pt, z_length=215pt)
let blue = Color("blue2")
let gold = Color("yellow2")
let left = ax.streamline(lorenz, seed=[10, 10, 10], dt=0.02, steps=1000, stride=2,
    fill=blue, stroke_width=1.2pt)
let right = ax.streamline(lorenz, seed=[10, 10, 10.001], dt=0.02, steps=1000, stride=2,
    fill=gold, stroke_width=1.2pt)

mut heading = -45deg
sig camera = Camera3D(azimuth=heading, elevation=19deg)

<Scene3D camera={camera}>
    {ax.frame(fill=Color("dark2"), stroke_width=0.8pt)}
    {left}{right}
    {Scatter3D([point_on_path3d(left, 1)], radius=2.4pt, fill=blue)}
    {Scatter3D([point_on_path3d(right, 1)], radius=2.4pt, fill=gold)}
</Scene3D>
animate(heading, to=315deg, duration=12s, ease="linear")
```

## Trường vector

`ax.vector_field` sử dụng cùng chữ ký hàm gọi lại để lấy mẫu trên một lưới và vẽ
các mũi tên biểu thị hướng dòng chảy. Các mũi tên tự rút ngắn mượt mà khi gần khoảng cách lưới; dùng
`max_length` hoặc `vector_scale` để kiểm soát độ dài mũi tên. Dùng
`Arrow3D(start, end)` cho một mũi tên riêng lẻ theo tọa độ thế giới.

```ebi-demo-open
fn twist(x: Number, y: Number, z: Number): List<Number, 3> {
    let radius_squared = x * x + y * y
    return [-y, x, radius_squared / (1 + radius_squared)]
}

let ax = ThreeDAxes(x_range=[-2, 2, 2], y_range=[-2, 2, 2], z_range=[-2, 2, 2],
    x_length=150pt, y_length=150pt, z_length=150pt)
let field = ax.vector_field(twist, samples=2, vector_scale=0.38, fill=Color("blue2"))
let up = Arrow3D([0pt, 0pt, -74pt], [0pt, 0pt, 93pt], stroke_width=2pt, fill=Color("orange3"))
mut heading = -65deg
sig camera = Camera3D(azimuth=heading, elevation=28deg)
<Scene3D camera={camera}>{field}{up}</Scene3D>
animate(heading, to=295deg, duration=8s, ease="linear")
```
