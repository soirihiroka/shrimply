# テクスチャ

`Texture` は不変の 2D ピクセルバッファであり、コードからの作成、ローカルパスや URL からの読み込み、QR コードからの生成、[GPU シェーダー](shaders.md#2d-pixel-shaders)を使った GPU 上での合成、シグナルによるリアクティブな処理、[`Image`](../elements/media.md) 要素での表示が可能です。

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


## テクスチャの作成と読み込み

```ebi-signature
read<Texture>(path: String): Texture
Texture(size: List<Number, 2>, pixels?: List<Color>, fill?: Color): Texture
Texture.qr_code(data: String, ec: "L" | "M" | "Q" | "H" = "M", quiet_zone: Number = 4, dark: Color = Color("#000000"), light: Color = Color("#ffffff"), module_size: Number = 1, version?: Number, mask?: Number, boost_ec: Bool = false): Texture
```

`read<Texture>` は、`.ebi` ファイルからの相対パス（`"images/earth.jpg"` など）または HTTPS URL（ブラウザー上ではサーバーが CORS を許可している必要があります）を受け取ります。対応しているビットマップ形式は、PNG、JPEG、AVIF、WebP、HEIF/HEIC、JPEG XL、GIF、BMP、TIFF、ICO、Radiance HDR、OpenEXR、DDS、Netpbm（PBM、PGM、PPM、PAM）、Farbfeld、TGA です。アニメーション画像の場合は、デフォルトフレームまたは最初のフレームが読み込まれます。

行優先順で `pixels` を渡すか、単色で塗りつぶす場合は `fill` を渡します（デフォルトでは透明です）。

```ebi
let photo = read<Texture>("images/earth.jpg")
<Image src={photo.grayscale()} width={170pt} height={170pt} fit="cover" rounded-lg/>
```

`Texture.qr_code` は UTF-8 テキストを標準の ISO/IEC 18004 QR コードの `Texture` にエンコードします。`ec`（`"L"`、`"M"`、`"Q"`、`"H"`）、モジュール単位の余白 `quiet_zone`（デフォルト `4`）、`dark`/`light` の色、任意の固定 `version`（`1..40`）および `mask`（`0..7`）、`boost_ec` を指定できます。デフォルトの `module_size=1` では 1 ピクセルが 1 QR モジュールに対応するため、`.size()` や `.pixel([x, y])` でモジュールを直接読み取ることができ、`<Image>` や [`<QrCode>`](../elements/media.md#qr-code) で鮮明に拡大縮小されます。中央にバッジを合成したりピクセルフィルターを適用したりする場合は `module_size` を大きくしてください。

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

## ジオメトリとフィルター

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

座標はピクセル単位です。`crop` と `pixel` には非負の整数が必要で、`pad` はデフォルトで中央配置となり、回転は時計回り、フィルタリングでは線形光でアルファを処理します。

`sample` は左上を `[0, 0]` とする正規化座標を使用し、ストレートアルファのリニア RGBA をバイリニア補間します。HDR 画像では 1 を超える RGB 値が返されることがあります。パノラマの継ぎ目をまたいでラップするには `repeat_x=true` を設定します。垂直座標は端にクランプされます。GPU 上でテクスチャをサンプリングするには、[メッシュフラグメントシェーダー](shaders.md#3d-mesh-shaders)のパラメーターとしてテクスチャをバインドします。1 つのフラグメント関数では最大 4 つの異なるテクスチャを使用できます。

時間経過に沿ってフィルターパラメーターをアニメーションさせるには、シグナルを渡します。

```ebi
let pattern = tile.resize(size=[12,12], filter="nearest").tile(size=[72,72])
mut radius = 0
sig filtered = pattern.blur(radius=radius)
<Image src={filtered} width={162pt}/>
animate(radius, to=4, duration=1.4s, ease="smootherstep")
```

## 色、マスク、合成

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

- 係数は非負です（`1` を指定するとチャンネルは変更されません）。
- `blend` には同じ寸法が必要であり、[`Color.mix`](../graphics.md#mixing-colors) と同じ色空間を使用します。
- `mask` は同じサイズのマスクテクスチャ（`channel="alpha"` または `"luma"`）を使ってアルファを乗算し、`with_alpha` はアルファを置換し、`cutout` は 2 値のアルファを生成します。
- `composite` は任意のサイズのテクスチャを符号付きピクセルオフセット位置に重ね合わせ、ベースの境界でクリッピングします。
- `draw` は Ebi の WebGPU レンダラーを使って 2D の `Element` スナップショットをベイクします（SVG ではなくビットマップまたは Ebi の図形を使用し、`ShaderTexture` には明示的な `size` を指定してください）。

```ebi
let mask = Texture(size=[96,96]).draw(
    <Box w-54 h-54 rounded-full fill="white" x_align={Align.Center} y_align={Align.Center}/>
)
let accent = Texture(size=[24,24], fill=Color("orange3")).with_alpha(alpha=0.8)
let layered = pattern.mask(mask=mask).composite(over=accent, at=[56,56])
```

すべての `Texture` メソッドは不変の値を返し、シグナルを受け付けます。画像、SVG、ビデオ、`<QrCode>` 要素、およびレイヤーごとの GPU `Effect` の表示については、[画像とビデオ](../elements/media.md)を参照してください。
