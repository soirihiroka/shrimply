# Texture

`Texture` là một bộ đệm pixel 2D bất biến mà bạn có thể tạo từ mã nguồn, nạp từ
đường dẫn cục bộ hoặc URL, tạo từ mã QR, tổng hợp trên GPU bằng một
[shader GPU](shaders.md#2d-pixel-shaders), xử lý phản ứng theo tín hiệu
và hiển thị trong một phần tử [`Image`](../elements/media.md).

```ebi-demo-open
let tile = Texture(size=[2,2], pixels=[Color("blue5"), Color("orange3"), Color("orange3"), Color("blue5")])
let texture = tile.resize(size=[24,24], filter="nearest").tile(size=[72,72])
mut hue = 0deg
sig processed = texture.hue(hue)
<Image src={texture} width={124pt} position={[-90pt,0pt]}/>
<Image src={processed} width={124pt} position={[90pt,0pt]}/>
animate(hue, to=120deg, duration=1.6s, ease="smootherstep")
animate(hue, to=0deg, duration=1.6s, ease="smootherstep")
```


## Tạo và nạp texture

```ebi-signature
read<Texture>(path: String): Texture
Texture(size: List<Number, 2>, pixels?: List<Color>, fill?: Color): Texture
Texture.qr_code(data: String, ec: "L" | "M" | "Q" | "H" = "M", quiet_zone: Number = 4, dark: Color = Color("#000000"), light: Color = Color("#ffffff"), module_size: Number = 1, version?: Number, mask?: Number, boost_ec: Bool = false): Texture
```

`read<Texture>` chấp nhận đường dẫn tương đối so với tệp `.ebi` (chẳng hạn như
`"images/earth.jpg"`) hoặc một URL HTTPS (trên trình duyệt, máy chủ phải cho phép
CORS). Các định dạng bitmap được hỗ trợ: PNG, JPEG, AVIF, WebP, HEIF/HEIC, JPEG XL, GIF, BMP,
TIFF, ICO, Radiance HDR, OpenEXR, DDS, Netpbm (PBM, PGM, PPM, PAM), Farbfeld
và TGA. Ảnh động sẽ nạp khung hình mặc định hoặc khung hình đầu tiên.

Truyền `pixels` theo thứ tự ưu tiên hàng hoặc `fill` để tô màu đồng nhất
(mặc định là trong suốt).

```ebi
let photo = read<Texture>("images/earth.jpg")
<Image src={photo.grayscale()} width={170pt} height={170pt} fit="cover" rounded-lg/>
```

`Texture.qr_code` mã hóa văn bản UTF-8 thành một `Texture` mã QR chuẩn
ISO/IEC 18004. Chọn `ec` (`"L"`, `"M"`, `"Q"` hoặc `"H"`), số mô-đun viền
`quiet_zone` (mặc định `4`), màu `dark`/`light`, tùy chọn `version` (`1..40`)
và `mask` (`0..7`) cố định cùng `boost_ec`. Ở giá trị mặc định
`module_size=1`, mỗi pixel là một mô-đun QR — nhờ đó `.size()` và
`.pixel([x, y])` đọc trực tiếp từng mô-đun, còn `<Image>` /
[`<QrCode>`](../elements/media.md#qr-code) phóng to sắc nét. Tăng
`module_size` khi ghép thêm huy hiệu ở giữa hoặc áp dụng bộ lọc pixel:

```ebi
let qr = Texture.qr_code(
    "https://shrimply.dev",
    ec="H",
    dark=Color("#111111"),
    light=Color("#ffffff"),
    module_size=8,
)
let [w, h] = qr.size()
let badge = Texture(size=[40, 40], fill=Color("blue3"))
<Image src={qr.composite(over=badge, at=[(w - 40) / 2, (h - 40) / 2])} width={160pt} rounded-lg/>
```

## Hình học và bộ lọc

```ebi-signature
texture.size(): List<Number, 2>
texture.pixel(at: List<Number, 2>): Color
texture.sample(uv: List<Number, 2>, repeat_x: Bool = false): List<Number, 4>
texture.crop(min: List<Number, 2>, size: List<Number, 2>): Texture
texture.resize(size: List<Number, 2>, filter: "nearest" | "triangle" | "catmull-rom" | "gaussian" | "lanczos3" = "lanczos3"): Texture
texture.flip(axes: "x" | "y" | "xy" = "x"): Texture
texture.rotate(angle: Angle = 90deg, expand: Bool = true, filter: "nearest" | "triangle" = "triangle", fill: Color = Color("transparent")): Texture
texture.pad(size: List<Number, 2>, at?: List<Number, 2>, fill: Color = Color("transparent")): Texture
texture.tile(size: List<Number, 2>): Texture
texture.blur(radius: Number = 2): Texture
texture.sharpen(radius: Number = 2, amount: Number = 1, threshold: Number = 0): Texture
```

Tọa độ tính theo pixel. `crop` và `pixel` yêu cầu số nguyên không âm,
`pad` mặc định căn giữa, phép xoay tính theo chiều kim đồng hồ và bộ lọc xử lý kênh alpha
trong ánh sáng tuyến tính.

`sample` dùng tọa độ chuẩn hóa với `[0, 0]` ở góc trên bên trái và
nội suy song tuyến trên RGBA tuyến tính không nhân trước alpha (straight-alpha). Ảnh HDR có thể trả về các giá trị RGB
lớn hơn 1. Đặt `repeat_x=true` để lặp liền mạch qua đường nối của ảnh toàn cảnh (panorama). Tọa độ
dọc luôn được giữ sát mép biên. Hãy truyền texture làm tham số cho một
[shader fragment của lưới](shaders.md#3d-mesh-shaders) để lấy mẫu chúng
trên GPU. Một hàm fragment có thể dùng tối đa bốn texture riêng biệt.

Truyền tín hiệu để tạo hoạt ảnh cho các tham số bộ lọc theo thời gian:

```ebi
let pattern = tile.resize(size=[12,12], filter="nearest").tile(size=[72,72])
mut radius = 0
sig filtered = pattern.blur(radius=radius)
<Image src={filtered} width={162pt}/>
animate(radius, to=4, duration=1.4s, ease="smootherstep")
```

## Màu sắc, mặt nạ và ghép lớp

```ebi-signature
texture.grayscale(): Texture
texture.invert(): Texture
texture.brightness(factor: Number = 1): Texture
texture.contrast(factor: Number = 1): Texture
texture.saturation(factor: Number = 1): Texture
texture.hue(angle: Angle): Texture
texture.blend(other: Texture, amount: Number = 0.5, space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab"): Texture
texture.composite(over: Texture, at: List<Number, 2> = [0, 0], mode: String = "normal", opacity: Number = 1): Texture
texture.mask(mask: Texture, channel: "alpha" | "luma" = "alpha"): Texture
texture.with_alpha(alpha: Number | Texture, channel: "alpha" | "luma" = "alpha"): Texture
texture.cutout(threshold: Number = 0.5): Texture
texture.draw(content: Element): Texture
```

- Các hệ số là số không âm (`1` giữ nguyên kênh không đổi).
- `blend` yêu cầu kích thước bằng nhau và sử dụng cùng các không gian màu như
  [`Color.mix`](../graphics.md#mixing-colors).
- `mask` nhân kênh alpha bằng một texture mặt nạ cùng kích thước (`channel="alpha"` hoặc
  `"luma"`), `with_alpha` thay thế kênh alpha và `cutout` tạo kênh alpha nhị phân.
- `composite` phủ chồng một texture có kích thước bất kỳ tại độ lệch pixel có dấu và cắt gọn
  theo khung biên của texture nền.
- `draw` kết xuất bản chụp một `Element` 2D bằng trình kết xuất WebGPU của Ebi (hãy dùng ảnh bitmap
  hoặc hình khối Ebi thay vì SVG, và cấp một `size` tường minh cho `ShaderTexture`):

```ebi
let mask = Texture(size=[96,96]).draw(
    <Box w-54 h-54 rounded-full fill="white" x_align={Align.Center} y_align={Align.Center}/>
)
let accent = Texture(size=[24,24], fill=Color("orange3")).with_alpha(alpha=0.8)
let layered = pattern.mask(mask=mask).composite(over=accent, at=[56,56])
```

Tất cả các phương thức của `Texture` đều trả về giá trị bất biến và chấp nhận tín hiệu. Để
hiển thị hình ảnh, SVG, video, phần tử `<QrCode>` và các `Effect` GPU theo từng lớp, xem
[Hình ảnh và Video](../elements/media.md).
