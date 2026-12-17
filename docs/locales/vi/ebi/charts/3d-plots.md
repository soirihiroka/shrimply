# Biểu đồ 3D

Vẽ đường cong 3D, bề mặt, đường dòng và trường vector trên `ThreeDAxes` bên
trong một [`Scene3D`](../elements/scenes.md#3d-scenes-and-geometry). Tạo hoạt
ảnh cho `depth` từ `0` đến `1` giúp chuyển đổi mượt mà giữa biểu đồ phẳng nhìn
từ trên xuống và phép chiếu 3D đầy đủ:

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

## Bề mặt và chuỗi dữ liệu 3D

| Phương thức | Vẽ gì |
| --- | --- |
| `ax.frame()` | Thước trục 3D và vạch chia để gắn bên trong `Scene3D`. |
| `ax.plot_surface(f)`, `ax.plot_parametric_surface(f)` | Trường độ cao `z = f(x, y)` hoặc bề mặt tham số `[x, y, z] = f(u, v)` (truyền `parameter=` cho tín hiệu trực tiếp, và giữ các chuỗi 3D trực tiếp bên trong `Scene3D` hoặc một ràng buộc `sig`). |
| `ax.plot_parametric_curve(f)`, `ax.plot_line_graph(points)`, `ax.scatter(points)` | Đường cong 3D, đường gấp khúc và đám mây điểm theo tọa độ dữ liệu. |
| `ax.c2p([x, y, z])`, `ax.p2c(point)` | Chuyển đổi giữa tọa độ dữ liệu 3D và độ dài trong không gian thế giới (để đặt [khối 3D, mũi tên hoặc nhãn `project3d`](../elements/scenes.md#3d-scenes-and-geometry)). |

## Trường dòng chảy và đường dòng

`ax.streamline(f, seed=..., dt=..., steps=..., stride=...)` tích phân hàm gọi
lại vận tốc 3D `[vx, vy, vz] = f(x, y, z)` từ một điểm hạt giống, trong khi
`ax.streamlines(f, seeds=...)` theo dõi một nhóm với kiểu dáng dùng chung.
`point_on_path3d(curve, progress)` lấy mẫu một điểm trong không gian thế giới
dọc theo quỹ đạo, và `StreamlineFlash` tạo hoạt ảnh cho một xung chuyển động dọc
theo đường đó:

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

`ax.vector_field(f, samples=..., vector_scale=..., max_length=...)` lấy mẫu cùng
hàm gọi lại 3D đó trên một lưới đều và vẽ các mũi tên chỉ hướng có tỷ lệ, thu
nhỏ mượt mà khi gần khoảng cách lưới:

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
