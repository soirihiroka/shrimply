# Vật liệu và hiệu ứng

Tạo bề mặt vật lý hoặc sinh theo thủ tục cho [`Box`](../layout.md) bằng `material=...`,
hoặc gắn các bước chỉnh pixel hậu xử lý trên GPU cho lớp hiển thị bằng `effects=[...]`.

## Vật liệu bề mặt

Một `Box` nhận một `Material` bên cạnh các thuộc tính bố cục và bo góc của nó
(dùng `corner_style="continuous"` để tạo góc squircle mượt mà):

```ebi-demo-open
fn<sig> sheen(ctx: ShaderContext, sig sweep: Number, shade: Color, shine: Color): Color {
    let light = max(0, 1 - 4 * abs(ctx.u - 0.45 * ctx.v - sweep))
    return Rgb(
        lerp(shade.to_rgb().red, shine.to_rgb().red, light),
        lerp(shade.to_rgb().green, shine.to_rgb().green, light),
        lerp(shade.to_rgb().blue, shine.to_rgb().blue, light),
    )
}

mut progress = 0.12
sig sweep = -0.42 + 1.46 * progress
let glass = Material.glass(blur=4pt, refraction=14pt, tint=Color("yellow1").alpha(24%))
let highlight = sheen(sweep=sweep, shade=Color("dark4"), shine=Color("blue1"))

<Box w-full h-full p-14 gap-10 flex-row items-center fill="dark4">
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Glass</Text>
        <Box w-full h-108 rounded-14 flex-row items-center justify-center fill="dark3" overflow="hidden">
            <Box absolute w-full h-full p-6 gap-5 flex-row>
                <Box flex-1 h-full rounded-3 fill="orange1"/>
                <Box flex-1 h-full rounded-3 fill="blue2"/>
                <Box flex-1 h-full rounded-3 fill="green1"/>
                <Box flex-1 h-full rounded-3 fill="purple2"/>
                <Box flex-1 h-full rounded-3 fill="yellow1"/>
            </Box>
            <Box w-76% h-66% rounded-18 corner_style="continuous" material={glass}/>
        </Box>
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Marble</Text>
        <Box w-full h-108 rounded-18 corner_style="continuous"
            material={Material.marble(color=Color("green1"), vein=Color("green5"), contrast=0.65)}/>
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Shader</Text>
        <Box w-full h-108 rounded-18 corner_style="continuous" material={Material.shader(shader=highlight)}/>
    </Box>
</Box>

animate(progress, to=1, duration=1.8s, ease="linear")
wait(350ms)
```

| Vật liệu | Tham số và hành vi |
| --- | --- |
| `Material.glass(blur?, refraction?, tint?)` | Khúc xạ và làm mờ phần vẽ trước đó trong cùng một lớp, với viền sáng và mép vát phản ứng theo độ sáng nền (`blur` và `refraction` tính theo điểm `pt`; kênh alpha của `tint` quyết định độ đậm màu nhuộm). |
| `Material.paper(color?, grain?, scale?, seed?)` | Sợi giấy mịn và nhiễu chuyển sắc nhẹ (`grain` trong `0..1`, `scale` trong `0.01..100`). Giá trị `seed` nguyên lặp lại nhất quán; giá trị `seed` thập phân chuyển mờ mượt giữa các mẫu lân cận. |
| `Material.eggshell(color?, grain?, scale?)` | Bề mặt lì lấm tấm mịn với biến thiên sắc độ dịu bên dưới lớp hạt, dùng chung `color`, `grain` và `scale` với `paper`. |
| `Material.marble(color?, vein?, contrast?, scale?)` | Đá có vân mềm (`color` và `vein` mặc định là `light1` và `light5`; `contrast` trong `0..1`, mặc định `0.35`; `scale` trong `0.01..100`). |
| `Material.hatches(color?, density?, angle?, width?, crosshatch?, length?, roughness?)` | Các bó nét mực chồng lớp vẽ đè lên `fill` của hộp (mặc định: `50` nét trên 100pt, rộng `0.45pt`, khoảng `45deg`; `roughness` trong `0..1`; `crosshatch=false` chỉ giữ một hướng chính). |
| `Material.shader(shader)` | Đánh giá một [pixel shader 2D](shaders.md#2d-pixel-shaders) (`ShaderContext -> Color`) trên bề mặt hộp, tự động cập nhật trực tiếp khi các đối số `sig` được ràng buộc thay đổi. |

### Giấy, vỏ trứng và nét gạch bóng

Lớp hoàn thiện bề mặt luôn neo cố định theo `Box` của nó khi hộp tịnh tiến hoặc xoay:

```ebi-demo-open
let blue = Color("blue1")
mut seed = 0
sig animated_paper = Material.paper(color=blue, seed=seed)
let ink = Color("dark4").alpha(72%)

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-156 gap-6 flex-col>
        <Text text-sm fill="light1">Animated paper</Text>
        <Box w-full h-134 rounded-6 material={animated_paper}/>
    </Box>
    <Box flex-1 h-156 gap-6 flex-col>
        <Text text-sm fill="light1">Eggshell</Text>
        <Box w-full h-134 rounded-6 material={Material.eggshell(color=blue)}/>
    </Box>
    <Box flex-1 h-156 gap-6 flex-col>
        <Text text-sm fill="light1">Crosshatch</Text>
        <Box w-full h-134 rounded-6 fill="light2" material={Material.hatches(color=ink)}/>
    </Box>
</Box>

animate(seed, to=2, duration=2.4s, ease="linear")
animate(seed, to=0, duration=2.4s, ease="linear")
```

## Hiệu ứng pixel GPU

Truyền tối đa tám giá trị `Effect` trong `effects=[...]` trên [`Image`](../elements/media.md),
[`Video`](../elements/media.md#video), `Box` dùng `Material`, hoặc toàn bộ một lớp
[`Scene3D`](../elements/scenes.md#3d-scenes-and-geometry). Các hiệu ứng chạy theo thứ tự
danh sách trên GPU và chấp nhận tín hiệu trực tiếp:

```ebi-demo-open
let base = Material.marble(color=Color("blue1"), vein=Color("blue5"), contrast=0.75)
mut stops = 0

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-148 gap-6 flex-col>
        <Text text-sm fill="light1">Color correction</Text>
        <Box w-full h-126 rounded-10 material={base}
            effects={[Effect.color_correction(exposure=stops, hue=40deg * stops)]}/>
    </Box>
    <Box flex-1 h-148 gap-6 flex-col>
        <Text text-sm fill="light1">Duotone</Text>
        <Box w-full h-126 rounded-10 material={base}
            effects={[Effect.duotone(shadow=Color("dark5"), highlight=Color("orange2"))]}/>
    </Box>
    <Box flex-1 h-148 gap-6 flex-col>
        <Text text-sm fill="light1">Posterize</Text>
        <Box w-full h-126 rounded-10 material={base}
            effects={[Effect.posterize(levels=5)]}/>
    </Box>
</Box>

animate(stops, to=1.1, duration=1.5s, ease="smootherstep")
animate(stops, to=0, duration=1.5s, ease="smootherstep")
```

| Hiệu ứng | Tham số |
| --- | --- |
| `Effect.color_correction(...)` | `exposure` (stop, mặc định `0`), `gamma` (`1`), `temperature`, `tint`, `brightness`, `contrast`, `hue` (`Angle`, `0deg`), `saturation` (`1`), `value` (`1`). |
| `Effect.invert(amount=1)` | Pha trộn hướng tới các kênh RGB đảo ngược (`0..1`). |
| `Effect.posterize(levels=6)` | Lượng tử hóa các kênh màu thành những dải rời rạc. |
| `Effect.duotone(shadow, highlight)` | Ánh xạ độ chói giữa hai đầu mút `Color`. |
| `Effect.threshold(threshold=0.5, low, high)` | Tách pixel tại ngưỡng độ chói thành màu `low` và `high`. |
| `Effect.channel_mixer(red, green, blue)` | Ánh xạ lại các kênh đầu ra RGB từ danh sách trọng số 3 phần tử `[r, g, b]`. |
