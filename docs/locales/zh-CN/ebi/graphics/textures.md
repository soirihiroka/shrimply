# 纹理

`Texture` 是一种不可变的二维像素缓冲区，你可以通过代码创建、从本地路径或 URL 加载、由二维码生成、使用 [GPU 着色器](shaders.md#2d-pixel-shaders)在 GPU 上合成、借助信号进行响应式处理，并在 [`Image`](../elements/media.md) 元素中显示。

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


## 创建与加载纹理

```ebi-signature
read<Texture>(path: String): Texture
Texture(size: List<Number, 2>, pixels?: List<Color>, fill?: Color): Texture
Texture.qr_code(data: String, ec: "L" | "M" | "Q" | "H" = "M", quiet_zone: Number = 4, dark: Color = Color("#000000"), light: Color = Color("#ffffff"), module_size: Number = 1, version?: Number, mask?: Number, boost_ec: Bool = false): Texture
```

`read<Texture>` 既支持相对于 `.ebi` 文件的路径（例如 `"images/earth.jpg"`），也支持 HTTPS URL（在浏览器中，服务器必须允许 CORS）。支持的位图格式包括：PNG、JPEG、AVIF、WebP、HEIF/HEIC、JPEG XL、GIF、BMP、TIFF、ICO、Radiance HDR、OpenEXR、DDS、Netpbm（PBM、PGM、PPM、PAM）、Farbfeld 和 TGA。动态图像会加载其默认帧或第一帧。

你可以按行主序传入 `pixels`，或通过 `fill` 指定纯色填充（默认透明）。

```ebi
let photo = read<Texture>("images/earth.jpg")
<Image src={photo.grayscale()} width={170pt} height={170pt} fit="cover" rounded-lg/>
```

`Texture.qr_code` 将 UTF-8 文本编码为标准的 ISO/IEC 18004 二维码 `Texture`。可指定 `ec`（`"L"`、`"M"`、`"Q"` 或 `"H"`）、`quiet_zone` 边框模块数（默认 `4`）、`dark`/`light` 颜色、可选的固定 `version`（`1..40`）与 `mask`（`0..7`），以及 `boost_ec`。在默认的 `module_size=1` 下，每个像素对应一个二维码模块——因此 `.size()` 和 `.pixel([x, y])` 可直接读取模块，`<Image>` 和 [`<QrCode>`](../elements/media.md#qr-code) 也能清晰缩放。需要在中央叠加徽章或应用像素滤镜时，请增大 `module_size`：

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

## 几何变换与滤镜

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

坐标单位为像素。`crop` 和 `pixel` 需要非负整数，`pad` 默认居中填充，旋转为顺时针方向，滤镜处理会在线性光照空间中处理 Alpha 通道。

`sample` 使用以左上角为 `[0, 0]` 的归一化坐标，并对直通 Alpha（straight-alpha）的线性 RGBA 执行双线性插值。HDR 图像可能返回大于 1 的 RGB 值。设置 `repeat_x=true` 可在全景图接缝处环绕采样。垂直坐标则会钳位到边缘。将纹理作为参数绑定到[网格片元着色器](shaders.md#3d-mesh-shaders)即可在 GPU 上对其采样。一个片元函数最多可使用四个不同的纹理。

传入信号即可随时间动态调整滤镜参数：

```ebi
let pattern = tile.resize(size=[12,12], filter="nearest").tile(size=[72,72])
mut radius = 0
sig filtered = pattern.blur(radius=radius)
<Image src={filtered} width={162pt}/>
animate(radius, to=4, duration=1.4s, ease="smootherstep")
```

## 颜色、遮罩与合成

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

- 系数须为非负数（`1` 表示保持该通道不变）。
- `blend` 要求两个纹理尺寸相同，并使用与 [`Color.mix`](../graphics.md#mixing-colors) 相同的色彩空间。
- `mask` 使用同尺寸的遮罩纹理（`channel="alpha"` 或 `"luma"`）乘以 Alpha 通道；`with_alpha` 会替换 Alpha 通道；`cutout` 则生成二值 Alpha 通道。
- `composite` 会将任意尺寸的纹理按带符号的像素偏移量叠加到底层纹理上，并裁剪到底层边界内。
- `draw` 使用 Ebi 的 WebGPU 渲染器烘焙二维 `Element` 快照（请使用位图或 Ebi 形状而非 SVG，并为 `ShaderTexture` 指定显式 `size`）：

```ebi
let mask = Texture(size=[96,96]).draw(
    <Box w-54 h-54 rounded-full fill="white" x_align={Align.Center} y_align={Align.Center}/>
)
let accent = Texture(size=[24,24], fill=Color("orange3")).with_alpha(alpha=0.8)
let layered = pattern.mask(mask=mask).composite(over=accent, at=[56,56])
```

所有 `Texture` 方法均返回不可变值并支持信号参数。关于显示图像、SVG、视频、`<QrCode>` 元素以及逐图层 GPU `Effect` 的说明，请参阅[图像与视频](../elements/media.md)。
