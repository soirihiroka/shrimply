# Shader

Viết các hàm Ebi định kiểu được biên dịch sang WebGPU shader cho texture 2D,
vật liệu hộp và lưới 3D lập trình được, dùng [áp dụng từng phần](../functions.md#partial-application)
để ràng buộc hằng số và uniform `sig` trực tiếp theo tên.

## Pixel shader 2D

Mọi hàm Ebi thuần túy hoặc `<sig>` nhận `ctx: ShaderContext` và trả về
`Color` đều có thể điều khiển `ShaderTexture(shader=...)` hoặc
[`Material.shader(shader=...)`](materials-and-effects.md#surface-materials):

```ebi-demo-open
fn<sig> rings(ctx: ShaderContext, sig phase: Number, shadow: Color, tint: Color): Color {
    let x = ctx.aspect * (2 * ctx.u - 1) - 0.26 * cos(phase)
    let y = 2 * ctx.v - 1 - 0.26 * sin(phase)
    let distance = hypot(x, y)
    let wave = 0.5 + 0.5 * cos(20 * distance - 3 * phase)
    let glow = wave * wave / (1 + 1.15 * distance * distance)
    return Rgb(
        lerp(shadow.to_rgb().red, tint.to_rgb().red, glow),
        lerp(shadow.to_rgb().green, tint.to_rgb().green, glow),
        lerp(shadow.to_rgb().blue, tint.to_rgb().blue, glow),
    )
}

fn<sig> plasma(ctx: ShaderContext, sig phase: Number): Color {
    let x = ctx.aspect * (2 * ctx.u - 1)
    let y = 2 * ctx.v - 1
    let flow_x = x + 0.38 * sin(2 * y + 0.95 * cos(3 * x + phase))
    let flow_y = y + 0.33 * cos(2.4 * x - 0.95 * sin(3 * y - phase))
    let current = sin(3.8 * flow_x + 2.6 * flow_y + 1.4 * sin(2.7 * flow_y - phase))
    let shear = cos(1.7 * flow_x - 4.6 * flow_y + 1.2 * sin(2.1 * flow_x + phase))
    let seam = sin(4.5 * flow_y + 2.4 * flow_x + 1.6 * current)
    let glow = 0.5 + 0.24 * current + 0.18 * shear + 0.08 * seam
    let rim = 1 - abs(seam)
    let hue = TAU * (0.56 + 0.89 * glow - 0.21 * shear)
    let highlight = glow * glow * (0.6 * glow + 0.18 * rim * rim)
    let chroma = 0.5 * glow * (1 - highlight)
    return Rgb(
        highlight + chroma * (1 + cos(hue)),
        highlight + chroma * (1 + cos(hue - TAU / 3)),
        highlight + chroma * (1 + cos(hue + TAU / 3)),
    )
}

mut progress = 0
sig phase = TAU * progress
let ripple_shader = rings(phase=phase, shadow=Color("dark4"), tint=Color("blue1"))
let plasma_shader = plasma(phase=phase)

<Box w-full h-full p-14 gap-10 flex-row fill="#11141D">
    <Box flex-1 h-full p-8 rounded-lg fill="#202638">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader=ripple_shader)}/>
    </Box>
    <Box flex-1 h-full p-8 rounded-lg fill="#302331">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader=plasma_shader)}/>
    </Box>
</Box>
animate(progress, to=1, duration=6s, ease="linear")
```

### `ShaderContext` và tập con shader

- `ctx.u`, `ctx.v` và `ctx.uv` là tọa độ chuẩn hóa trong `0..1`
  tính từ góc trên bên trái; `ctx.resolution` là `[width, height]` theo
  pixel; `ctx.aspect` là `width / height`; `ctx.dpi` là DPI của khung nhìn.
- Bỏ qua `size` trên `ShaderTexture(shader=...)` để tự động khớp với kích thước pixel
  của [`Image`](../elements/media.md) hiển thị nó, hoặc truyền `size=[w, h]` để tạo
  [`Texture`](textures.md) có kích thước cố định.
- `Number` không đơn vị, `Bool`, `Color`, và `List` số có kích thước cố định.
  Các đối số `sig` được ràng buộc sẽ được lấy mẫu lại ở mỗi khung hình.
- Số học, so sánh, `let`, `if`, `return`, truy cập danh sách bằng chỉ số hằng,
  `Rgb`, hằng `Color`, đọc kênh `.to_rgb()`, các hàm toán học dùng chung và gọi
  hàm trợ giúp thuần túy (được tính bằng số thực dấu phẩy động 32-bit trên GPU).
- `shader_wgsl(shader=ripple_shader)` trả về chuỗi mã nguồn compute shader
  WGSL đã biên dịch mà không chạy một lượt GPU.

## Toán học và nhiễu dùng chung trên CPU và GPU

Biểu thức Ebi thông thường và GPU shader dùng chung các phép toán vô hướng (`fract`,
`lerp`, `smoothstep`, `clamp`, lượng giác), phép toán vector trên danh sách số 2–4 phần tử
(`dot`, `norm`, `normalize`, và `cross` 3 phần tử, trong đó chuẩn hóa vector không trả về
không), cùng nhiễu gradient 2D kèm đạo hàm giải tích:

| Hàm | Trả về | Lưới và nội suy |
| --- | --- | --- |
| `perlin_noise([x, y])` | `[value, dx, dy]` | Nhiễu Perlin cải tiến với nội suy bậc năm trên lưới vuông. |
| `simplex_noise([x, y])` | `[value, dx, dy]` | Nhiễu gradient simplex với suy giảm xuyên tâm trên lưới tam giác. |

## Shader lưới 3D

[`Mesh3D`](../elements/scenes.md#3d-scenes-and-geometry) hỗ trợ bốn giai đoạn GPU
tùy chọn, giúp dịch chuyển và tô bóng lưới có sẵn hoặc sinh đỉnh và tam giác theo thủ tục
trên GPU. Đặt `opaque=true` khi đầu ra fragment luôn hoàn toàn đục để bỏ qua lượt xử lý
trong suốt.

| Tham số `Mesh3D` | Tham số ngữ cảnh | Kiểu trả về | Mục đích |
| --- | --- | --- | --- |
| `vertex` | `ctx: VertexContext` (`{position: List<Length, 3>, normal: List<Number, 3>}`) | `List<Length, 3>` hoặc `{position: List<Length, 3>, varying: V}` | Dịch chuyển đỉnh trong không gian đối tượng và tùy chọn xuất tối đa 8 thành phần `varying` nội suy. |
| `fragment` | `ctx: FragmentContext` (`{position, normal, front_facing: Bool, pixel_size: Length}`), kèm `varying: V` tùy chọn | `Color` | Tô bóng từng fragment; có thể ràng buộc tối đa 4 đối số [`Texture`](textures.md) và gọi `tex.sample(uv, repeat_x=...)`. |
| `generate_vertex` (với `vertex_count`) | `ctx: MeshIndex` (`{index, vertex_count, triangle_count}`) | `MeshVertex` (`{position: List<Length, 3>, normal: List<Number, 3>}`) | Dựng đỉnh lưới theo thủ tục trên GPU mà không cần tải danh sách đỉnh từ CPU. |
| `generate_triangle` (với `triangle_count`) | `ctx: MeshIndex` (`{index, vertex_count, triangle_count}`) | `List<Number, 3>` | Xuất bộ ba chỉ số đỉnh đánh số từ 0 `[i0, i1, i2]` trên GPU. |

### Biến dạng đỉnh và fragment

```ebi-scene
../scenes/mesh_ball.ebi
```

### Sinh lưới thủ tục trên GPU (đại dương)

Lưới đại dương sinh theo thủ tục trên GPU bằng `generate_vertex` và `generate_triangle`:

```ebi-scene
../scenes/mesh_shaders.ebi
```

[Mã nguồn cảnh](../scenes/mesh_shaders.ebi) ·
[Kloppenheim 06 (Pure Sky) HDRI, CC0](https://polyhaven.com/a/kloppenheim_06_puresky) ·
[Crest](https://github.com/ivdstudios/crest-oceanrender) ·
[Các quãng tám nhiễu của Blender](https://docs.blender.org/manual/en/5.3/render/shader_nodes/textures/noise.html)
