# 紋理

`Texture` 是不可變的 2D 像素緩衝區，你可以從程式碼建立、從本機路徑或 URL 載入、由 QR Code 產生、透過 [GPU 著色器](shaders.md#2d-pixel-shaders)在 GPU 上合成、使用訊號進行反應式處理，並在 [`Image`](../elements/media.md) 元素中顯示。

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


## 建立與載入紋理

```ebi-signature
read<Texture>(path: String): Texture
Texture(size: List<Number, 2>, pixels?: List<Color>, fill?: Color): Texture
Texture.qr_code(data: String, ec: "L" | "M" | "Q" | "H" = "M", quiet_zone: Number = 4, dark: Color = Color("#000000"), light: Color = Color("#ffffff"), module_size: Number = 1, version?: Number, mask?: Number, boost_ec: Bool = false): Texture
```

`read<Texture>` 接受相對於 `.ebi` 檔案的路徑（例如 `"images/earth.jpg"`）或 HTTPS URL（在瀏覽器中，伺服器必須允許 CORS）。支援的點陣圖格式：PNG、JPEG、AVIF、WebP、HEIF/HEIC、JPEG XL、GIF、BMP、TIFF、ICO、Radiance HDR、OpenEXR、DDS、Netpbm（PBM、PGM、PPM、PAM）、Farbfeld 與 TGA。動畫圖片會載入其預設或第一個影格。

傳入列主序（row-major）的 `pixels`，或使用 `fill` 填入純色（預設為透明）。

```ebi
let photo = read<Texture>("images/earth.jpg")
<Image src={photo.grayscale()} width={170pt} height={170pt} fit="cover" rounded-lg/>
```

`Texture.qr_code` 會將 UTF-8 文字編碼為標準 ISO/IEC 18004 QR Code `Texture`。可選擇 `ec`（`"L"`、`"M"`、`"Q"` 或 `"H"`）、`quiet_zone` 邊框模組數（預設 `4`）、`dark`/`light` 色彩、選用的固定 `version`（`1..40`）與 `mask`（`0..7`），以及 `boost_ec`。在預設的 `module_size=1` 下，每個像素就是一個 QR 模組——因此 `.size()` 與 `.pixel([x, y])` 可直接讀取模組，`<Image>` 與 [`<QrCode>`](../elements/media.md#qr-code) 也能清晰縮放。在中央合成徽章或套用像素濾鏡時，請調高 `module_size`：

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

## 幾何與濾鏡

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

座標單位為像素。`crop` 與 `pixel` 需要非負整數，`pad` 預設置中，旋轉為順時針方向，且濾鏡會在線性光下處理 Alpha 通道。

`sample` 使用標準化座標，左上角為 `[0, 0]`，並對非預乘 Alpha（straight-alpha）線性 RGBA 進行雙線性內插。HDR 圖片可能會回傳大於 1 的 RGB 值。設定 `repeat_x=true` 可跨全景圖接縫環繞取樣；垂直座標則會夾限（clamp）至邊緣。將紋理繫結為[網格片段著色器](shaders.md#3d-mesh-shaders)的參數即可在 GPU 上對其取樣。單一片段函式最多可使用四個不同的紋理。

傳入訊號即可隨時間製作濾鏡參數的動畫：

```ebi
let pattern = tile.resize(size=[12,12], filter="nearest").tile(size=[72,72])
mut radius = 0
sig filtered = pattern.blur(radius=radius)
<Image src={filtered} width={162pt}/>
animate(radius, to=4, duration=1.4s, ease="smootherstep")
```

## 顏色、遮罩與合成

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

- 係數為非負數（`1` 表示該通道保持不變）。
- `blend` 要求兩者尺寸相同，並使用與 [`Color.mix`](../graphics.md#mixing-colors) 相同的色彩空間。
- `mask` 會使用相同尺寸的遮罩紋理（`channel="alpha"` 或 `"luma"`）來乘算 Alpha，`with_alpha` 會取代 Alpha，而 `cutout` 則會產生二元 Alpha。
- `composite` 會在指定的有符號像素偏移位置疊加任意尺寸的紋理，並裁切至基礎紋理的邊界。
- `draw` 會使用 Ebi 的 WebGPU 算繪器烘焙 2D `Element` 快照（請使用點陣圖或 Ebi 形狀而非 SVG，並為 `ShaderTexture` 指定明確的 `size`）：

```ebi
let mask = Texture(size=[96,96]).draw(
    <Box w-54 h-54 rounded-full fill="white" x_align={Align.Center} y_align={Align.Center}/>
)
let accent = Texture(size=[24,24], fill=Color("orange3")).with_alpha(alpha=0.8)
let layered = pattern.mask(mask=mask).composite(over=accent, at=[56,56])
```

所有 `Texture` 方法都會回傳不可變的值並接受訊號。若要了解如何顯示圖片、SVG、影片、`<QrCode>` 元件以及各圖層的 GPU `Effect`，請參閱[圖片與影片](../elements/media.md)。
