# 텍스처

`Texture`는 코드로 생성하거나, 로컬 경로 또는 URL에서 로드하거나, QR 코드에서 생성하거나,
[GPU 셰이더](shaders.md#2d-pixel-shaders)로 GPU에서 합성하거나, 시그널을 통해 반응형으로 처리하고,
[`Image`](../elements/media.md) 요소에 표시할 수 있는 불변 2D 픽셀 버퍼입니다.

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


## 텍스처 생성 및 로드

```ebi-signature
read<Texture>(path: String): Texture
Texture(size: List<Number, 2>, pixels?: List<Color>, fill?: Color): Texture
Texture.qr_code(data: String, ec: "L" | "M" | "Q" | "H" = "M", quiet_zone: Number = 4, dark: Color = Color("#000000"), light: Color = Color("#ffffff"), module_size: Number = 1, version?: Number, mask?: Number, boost_ec: Bool = false): Texture
```

`read<Texture>`는 `.ebi` 파일 기준 상대 경로(예: `"images/earth.jpg"`) 또는
HTTPS URL(브라우저에서는 서버가 CORS를 허용해야 함)을 받습니다. 지원되는 비트맵 형식은 PNG, JPEG, AVIF, WebP, HEIF/HEIC, JPEG XL, GIF, BMP,
TIFF, ICO, Radiance HDR, OpenEXR, DDS, Netpbm(PBM, PGM, PPM, PAM), Farbfeld,
TGA입니다. 애니메이션 이미지는 기본 프레임 또는 첫 번째 프레임을 로드합니다.

행 우선 순서로 `pixels`를 전달하거나, 단색을 위해 `fill`을 전달하세요(기본값은 투명).

```ebi
let photo = read<Texture>("images/earth.jpg")
<Image src={photo.grayscale()} width={170pt} height={170pt} fit="cover" rounded-lg/>
```

`Texture.qr_code`는 UTF-8 텍스트를 표준 ISO/IEC 18004 QR 코드 `Texture`로 인코딩합니다.
`ec`(`"L"`, `"M"`, `"Q"`, `"H"`), 테두리 모듈 수 `quiet_zone`(기본값 `4`), `dark`/`light` 색상,
선택적 고정 `version`(`1..40`) 및 `mask`(`0..7`), `boost_ec`를 지정할 수 있습니다.
기본값 `module_size=1`에서는 각 픽셀이 하나의 QR 모듈에 해당하므로 `.size()`와 `.pixel([x, y])`로
모듈을 직접 읽을 수 있고, `<Image>`와 [`<QrCode>`](../elements/media.md#qr-code)가 이를 선명하게
스케일링합니다. 중앙 배지를 합성하거나 픽셀 필터를 적용할 때는 `module_size`를 늘리세요:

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

## 지오메트리 및 필터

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

좌표는 픽셀 단위입니다. `crop`과 `pixel`에는 음이 아닌 정수가 필요하며,
`pad`는 기본적으로 가운데 정렬되고, 회전은 시계 방향이며, 필터링은 선형 광(linear light)에서
알파를 처리합니다.

`sample`은 왼쪽 상단을 `[0, 0]`으로 하는 정규화된 좌표를 사용하며,
스트레이트 알파(straight-alpha) 선형 RGBA를 쌍선형 보간(bilinear interpolation)합니다.
HDR 이미지는 1보다 큰 RGB 값을 반환할 수 있습니다. 파노라마의 이음매를 가로질러 래핑하려면
`repeat_x=true`를 설정하세요. 수직 좌표는 가장자리에 고정(clamp)됩니다.
GPU에서 샘플링하려면 텍스처를 [메시 프래그먼트 셰이더](shaders.md#3d-mesh-shaders)의
매개변수로 바인딩하세요. 프래그먼트 함수는 최대 4개의 서로 다른 텍스처를 사용할 수 있습니다.

시간에 따라 필터 매개변수를 애니메이션화하려면 시그널을 전달하세요:

```ebi
let pattern = tile.resize(size=[12,12], filter="nearest").tile(size=[72,72])
mut radius = 0
sig filtered = pattern.blur(radius=radius)
<Image src={filtered} width={162pt}/>
animate(radius, to=4, duration=1.4s, ease="smootherstep")
```

## 색상, 마스크 및 합성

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

- 배율(factor)은 음수가 아니어야 합니다(`1`은 채널을 변경하지 않고 유지합니다).
- `blend`는 크기가 같아야 하며 [`Color.mix`](../graphics.md#mixing-colors)와 동일한 색상 공간을 사용합니다.
- `mask`는 같은 크기의 마스크 텍스처(`channel="alpha"` 또는 `"luma"`)를 사용하여 알파를 곱하고, `with_alpha`는 알파를 교체하며, `cutout`은 이진 알파를 생성합니다.
- `composite`는 부호 있는 픽셀 오프셋 위치에 임의 크기의 텍스처를 오버레이하고 기본 경계에 맞춰 클리핑합니다.
- `draw`는 Ebi의 WebGPU 렌더러로 2D `Element` 스냅샷을 베이크합니다(SVG 대신 비트맵이나 Ebi 모양을 사용하고, `ShaderTexture`에는 명시적인 `size`를 지정하세요):

```ebi
let mask = Texture(size=[96,96]).draw(
    <Box w-54 h-54 rounded-full fill="white" x_align={Align.Center} y_align={Align.Center}/>
)
let accent = Texture(size=[24,24], fill=Color("orange3")).with_alpha(alpha=0.8)
let layered = pattern.mask(mask=mask).composite(over=accent, at=[56,56])
```

모든 `Texture` 메서드는 불변 값을 반환하며 시그널을 받을 수 있습니다.
이미지, SVG, 비디오, `<QrCode>` 요소 및 레이어별 GPU `Effect`를 표시하는 방법은
[이미지 및 비디오](../elements/media.md)를 참조하세요.
