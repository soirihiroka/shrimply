# Scene3D

Đặt các đối tượng 3D bên trong một `Scene3D` để chúng dùng chung máy quay và bộ đệm chiều sâu. Định vị lớp kết quả trên khung vẽ bằng các điều khiển bố cục và hoạt ảnh giống như một Box.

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

`Transform3D` áp dụng phép co giãn đồng đều, xoay theo các trục x/y/z, rồi tịnh tiến. Bạn có thể dùng tín hiệu cho bất kỳ đầu vào biến đổi nào. Máy quay chấp nhận `azimuth`, `elevation`, `roll`, `target`, `zoom` và `focal_distance`. Bật `perspective` để dùng phép chiếu phối cảnh.

## Hình học

| Dùng | Để tạo |
| --- | --- |
| `Cube(size)`, `Prism([width, length, height])` | Các khối hộp đặc. |
| `Sphere`, `Torus`, `Cylinder`, `Cone` | Các khối tròn có thể cấu hình bán kính và độ phân giải lấy mẫu. |
| `Line3D(start, end)`, `Dot3D(point)` | Đoạn hình trụ hoặc điểm đánh dấu hình cầu tại một điểm trong không gian thế giới. |
| `Arrow3D(start, end)` | Mũi tên có kiểm tra chiều sâu với đầu mũi tên luôn hướng về màn hình. |
| `Mesh3D(points, triangles)` | Lưới đa giác với chỉ số tam giác bắt đầu từ 0. Mỗi điểm là `[x, y, z]` theo đơn vị độ dài. |
| `SurfaceGrid(points, columns)` | Bề mặt tạo từ các hàng điểm với số cột cố định. |
| `Path3D`, `Scatter3D`, `Wireframe` | Đường dẫn, điểm đánh dấu và cạnh lưới có độ dày theo màn hình. |

Các khối đặc và lưới có chỉ số được đổ bóng theo mặc định. Dùng `smooth=true` trên `Sphere`, `Torus` hoặc `Dot3D` để nội suy ánh sáng mượt trên bề mặt. Một `Mesh3D` có thể cung cấp một hướng pháp tuyến trong `normals` cho mỗi đỉnh. Ví dụ trên đặt một quả cầu đổ bóng mượt ở tâm phần lỗ của hình xuyến đổ bóng phẳng. Khối lập phương cũng được đổ bóng phẳng. Truyền `lit=false` để giữ nguyên màu tô đã chỉ định. Dùng màu có kênh alpha để tạo hiệu ứng bán trong suốt. WebGPU giải quyết khả năng hiển thị của vật thể đục theo từng mẫu và ghép hợp hình học bán trong suốt bằng kỹ thuật pha trộn có trọng số.

## Đặt biểu đồ và chú thích trong cảnh

`ThreeDAxes.frame()`, `ax.plot_surface(f)` và `ax.plot_parametric_curve(f)` tạo ra các đối tượng cho cùng một `Scene3D`. Dùng `ax.c2p([x, y, z])` để đặt các khối đặc tại tọa độ dữ liệu. Xem [Biểu đồ 3D](charts/3d-plots.md) để biết về chuyển cảnh máy quay, bề mặt, đường dòng và trường vector.

Để một nhãn thẳng đứng bám theo một điểm trong cảnh, hãy dùng `project3d(point, camera, depth=depth)` làm vị trí 2D của nó. Đặt nhãn trực tiếp trong khung vẽ nếu muốn vị trí của nó độc lập với máy quay.

## Shader lưới

Đặt `opaque = true` trên một `Mesh3D` có fragment shader hoặc màu tô luôn xuất ra
màu đục hoàn toàn để WebGPU có thể bỏ qua lượt xử lý trong suốt.

```ebi-demo-open
fn stretch(ctx: VertexContext): List<Length, 3> {
    let p = ctx.position
    return [p[0], p[1], p[2] * 1.4]
}

fn shade(ctx: FragmentContext): Color {
    let light = 0.25 + 0.75 * max(0, ctx.normal[0] * 0.6 + ctx.normal[2] * 0.8)
    return Rgb(0.3 * light, 0.7 * light, light)
}

let ball = Sphere(radius=54pt, smooth=true)
<Scene3D>
    {Mesh3D(ball.points, ball.triangles, normals=ball.normals, vertex=stretch, fragment=shade)}
</Scene3D>
```

### Đại dương chuyển động

GPU tạo ra ba mức lưới với 289, 145 và 73 đỉnh theo mỗi chiều.
Các tam giác nối các mức lân cận dọc theo cạnh chung của chúng. Các dải sóng mờ dần
khi bước sóng của chúng tiến gần đến khoảng cách lưới hoặc khoảng cách pixel cục bộ.
Một con sóng lừng dài dịu nhẹ nằm bên dưới hai dải sóng
cỡ trung mạnh hơn và một lớp sóng gợn hình học mịn hơn. Sóng lừng dài và
sóng chính sử dụng nhiễu Perlin cải tiến, tiếp theo là nhiễu simplex cho
sóng phụ và sóng gợn. Một phép biến dạng simplex làm thay đổi khoảng cách và hướng của
các đỉnh sóng. Vertex shader dịch chuyển lưới và tính toán tán xạ dưới
bề mặt cho các đỉnh sóng ngược sáng. Fragment shader dùng cùng trường sóng đó
cho pháp tuyến bề mặt, thêm bọt trắng vỡ trên các đỉnh sóng cao, và dùng
`FragmentContext.pixel_size` để lọc tám quãng tám của các gợn sóng simplex.
Bầu trời và phản xạ Fresnel lấy mẫu cùng một ảnh toàn cảnh HDR tải từ xa.

```ebi-scene
../scenes/mesh_shaders.ebi
```

[Mã nguồn cảnh](../scenes/mesh_shaders.ebi) ·
[HDRI Kloppenheim 06 (Pure Sky), CC0](https://polyhaven.com/a/kloppenheim_06_puresky) ·
[Crest](https://github.com/ivdstudios/crest-oceanrender) ·
[Các quãng tám nhiễu trong Blender](https://docs.blender.org/manual/en/5.3/render/shader_nodes/textures/noise.html)
