# Cảnh 2D và 3D

`Scene2D` và `Scene3D` đóng khung các phần tử hoặc đối tượng 3D thông qua một máy quay có thể tạo hoạt ảnh, đồng thời cung cấp các hàm chiếu tương ứng để các chú thích 2D thẳng đứng có thể bám theo các điểm trong không gian thế giới.

| Chiều | Vùng chứa | Máy quay | Phép chiếu thế giới ↔ màn hình |
| --- | --- | --- | --- |
| **2D** | `Scene2D(camera=...)` | `Camera2D(target=[0pt, 0pt], zoom=1, rotation=0deg)` | `project2d(point, camera)` và `unproject2d(pos, camera)` |
| **3D** | `Scene3D(camera=..., depth=1)` (bí danh `Plot3D`) | `Camera3D(azimuth, elevation, roll, target, zoom, perspective, focal_distance)` | `project3d(point, camera, depth=depth)` |

Cả hai vùng chứa đều là các `Element` thông thường mà bạn có thể định kích thước, cắt (`overflow="hidden"`) và đặt bên trong một [`Box`](../layout.md). Hãy giữ các lớp phủ HUD cố định và nhãn thẳng đứng bên ngoài vùng chứa cảnh để phép xoay và thu phóng máy quay không làm méo chữ của chúng.

## Cảnh và máy quay 2D

```ebi-scene
../scenes/camera.ebi
```

- `Camera2D(target=[x, y], zoom=1, rotation=0deg)` căn giữa `target` trong khung nhìn `Scene2D`. `zoom` phải luôn dương; `rotation` dương xoay máy quay theo chiều kim đồng hồ (làm nội dung hiển thị xoay ngược chiều kim đồng hồ).
- `project2d(point, camera)` ánh xạ một điểm thế giới 2D sang tọa độ màn hình tính từ tâm khung nhìn (dùng cho các nhãn thẳng đứng như *Finish* ở trên), và `unproject2d(position, camera)` ánh xạ ngược lại. Cả hai đều nhận giá trị `sig` phản ứng.
- Bên trong hoặc bên ngoài `Scene2D`, hãy dùng [`Attach(...)`](../layout.md#attachments-and-layout-queries) khi một phần tử 2D cần bám trực tiếp theo ranh giới bố cục của một phần tử khác.

## Cảnh và hình học 3D

Đặt các khối đặc 3D, lưới và [biểu đồ 3D](../charts/3d-plots.md) trong cùng một `Scene3D` để chúng dùng chung một máy quay động và bộ đệm độ sâu WebGPU:

```ebi-demo-open
let block = Cube(84pt, fill=Color("blue2"))
let ball = Sphere(radius=39pt, samples=28, smooth=true, fill=Color("orange2"))
let ring = Torus(radius=62pt, tube_radius=12pt, samples=28, smooth=false, fill=Color("green3"))
let center = [72pt, 0pt, 0pt]
mut spin = 0deg
mut heading = -75deg
sig camera = Camera3D(azimuth=heading, elevation=22deg, zoom=0.82, perspective=true)
<Scene3D camera={camera}>
    {Transform3D(block, translation=[-101pt, 0pt, 0pt], rotation=[0deg, spin, spin])}
    {Transform3D(ball, translation=center)}
    {Transform3D(ring, translation=center, rotation=[68deg + spin, 0deg, 0deg])}
</Scene3D>
<Animation flow="parallel">
    {animate(spin, to=360deg, duration=6s, ease="linear")}
    <Animation flow="sequence">
        {animate(heading, to=-105deg, duration=3s, ease="smootherstep")}
        {animate(heading, to=-75deg, duration=3s, ease="smootherstep")}
    </Animation>
</Animation>
```

`Transform3D(object, scale=..., rotation=[rx, ry, rz], translation=[x, y, z])` áp dụng co giãn đồng nhất, xoay theo trục XYZ và tịnh tiến theo đúng thứ tự đó; mọi đầu vào đều chấp nhận tín hiệu.

### Khối đặc, hình nguyên thủy và lưới

| Hàm khởi tạo | Hình học |
| --- | --- |
| `Cube(size)`, `Prism([width, length, height])` | Các khối đặc dạng hình hộp. |
| `Sphere`, `Torus`, `Cylinder`, `Cone` | Các khối đặc mặt cong có thể cấu hình `radius` và `samples` (`smooth=true` trên `Sphere`, `Torus` hoặc `Dot3D` nội suy pháp tuyến bề mặt). |
| `Line3D(start, end)`, `Dot3D(point)`, `Arrow3D(start, end)` | Đoạn hình trụ, điểm đánh dấu hình cầu và mũi tên kiểm tra độ sâu với đầu hướng về phía màn hình. |
| `Mesh3D(points, triangles, normals=...)` | Lưới tam giác đánh chỉ số (các điểm `[x, y, z]` theo đơn vị độ dài, các bộ ba chỉ số bắt đầu từ 0, `normals` tùy chọn cho từng đỉnh và [shader lưới GPU](../graphics/shaders.md#3d-mesh-shaders) tùy chọn). |
| `SurfaceGrid(points, columns)` | Bề mặt đỉnh động được dựng từ các điểm xếp theo hàng với số cột cố định. |
| `Path3D`, `Scatter3D`, `Wireframe` | Đường gấp khúc 3D theo độ rộng màn hình, đám mây điểm và các cạnh lưới. |

Khối đặc và lưới được chiếu sáng theo mặc định; truyền `lit=false` để dùng màu phẳng không chiếu sáng, hoặc dùng một `Color` bán trong suốt để tạo độ trong suốt.

### Kết hợp biểu đồ 3D, nhãn và shader

- Các đối tượng `ThreeDAxes` (`ax.frame()`, `ax.plot_surface(f)`, `ax.plot_parametric_curve(f)`) được gắn trực tiếp trong `Scene3D`, và `ax.c2p([x, y, z])` chuyển đổi tọa độ dữ liệu sang độ dài không gian thế giới; xem [Biểu đồ và Trường 3D](../charts/3d-plots.md).
- Ràng buộc `position` của một nhãn với `project3d(world_point, camera, depth=depth)` bên ngoài `Scene3D` để nó bám theo điểm 3D mà vẫn nằm phẳng trên màn hình.
- Xem [GPU Shader](../graphics/shaders.md#3d-mesh-shaders).
