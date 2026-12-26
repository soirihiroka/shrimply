# Текстуры

`Texture` — это неизменяемый двумерный буфер пикселей, который можно создать из кода, загрузить по локальному пути или URL, сгенерировать из QR-кода, синтезировать на GPU с помощью [GPU-шейдера](shaders.md#2d-pixel-shaders), реактивно обработать с использованием сигналов и отобразить в элементе [`Image`](../elements/media.md).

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


## Создание и загрузка текстур

```ebi-signature
read<Texture>(path: String): Texture
Texture(size: List<Number, 2>, pixels?: List<Color>, fill?: Color): Texture
Texture.qr_code(data: String, ec: "L" | "M" | "Q" | "H" = "M", quiet_zone: Number = 4, dark: Color = Color("#000000"), light: Color = Color("#ffffff"), module_size: Number = 1, version?: Number, mask?: Number, boost_ec: Bool = false): Texture
```

`read<Texture>` принимает либо путь относительно файла `.ebi` (например, `"images/earth.jpg"`), либо HTTPS-URL (в браузере сервер должен разрешать CORS). Поддерживаемые растровые форматы: PNG, JPEG, AVIF, WebP, HEIF/HEIC, JPEG XL, GIF, BMP, TIFF, ICO, Radiance HDR, OpenEXR, DDS, Netpbm (PBM, PGM, PPM, PAM), Farbfeld и TGA. Для анимированных изображений загружается кадр по умолчанию или первый кадр.

Передайте `pixels` в построчном порядке или `fill` для сплошного цвета (по умолчанию прозрачного).

```ebi
let photo = read<Texture>("images/earth.jpg")
<Image src={photo.grayscale()} width={170pt} height={170pt} fit="cover" rounded-lg/>
```

`Texture.qr_code` кодирует текст UTF-8 в стандартную текстуру `Texture` QR-кода ISO/IEC 18004. Доступны параметры `ec` (`"L"`, `"M"`, `"Q"` или `"H"`), рамка `quiet_zone` в модулях (по умолчанию `4`), цвета `dark`/`light`, необязательные фиксированные `version` (`1..40`) и `mask` (`0..7`), а также `boost_ec`. При значении по умолчанию `module_size=1` каждый пиксель соответствует одному модулю QR-кода, поэтому `.size()` и `.pixel([x, y])` обращаются к модулям напрямую, а `<Image>` и [`<QrCode>`](../elements/media.md#qr-code) масштабируют его чётко. Увеличивайте `module_size`, когда накладываете центральный значок или применяете пиксельные фильтры:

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

## Геометрия и фильтры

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

Координаты задаются в пикселях. `crop` и `pixel` требуют неотрицательных целых чисел, `pad` по умолчанию центрирует, поворот выполняется по часовой стрелке, а фильтрация обрабатывает альфа-канал в линейном световом пространстве.

`sample` использует нормализованные координаты с началом `[0, 0]` в левом верхнем углу и выполняет билинейную интерполяцию линейного RGBA с прямым альфа-каналом. HDR-изображения могут возвращать значения RGB больше 1. Задайте `repeat_x=true` для зацикливания через шов панорамы. Вертикальная координата ограничивается краем текстуры. Привяжите текстуры как параметры к [фрагментному шейдеру меша](shaders.md#3d-mesh-shaders), чтобы семплировать их на GPU. Фрагментная функция может использовать до четырёх различных текстур.

Передайте сигнал, чтобы анимировать параметры фильтра во времени:

```ebi
let pattern = tile.resize(size=[12,12], filter="nearest").tile(size=[72,72])
mut radius = 0
sig filtered = pattern.blur(radius=radius)
<Image src={filtered} width={162pt}/>
animate(radius, to=4, duration=1.4s, ease="smootherstep")
```

## Цвет, маски и композитинг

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

- Множители неотрицательны (`1` оставляет канал без изменений).
- `blend` требует одинаковых размеров и использует те же цветовые пространства, что и [`Color.mix`](../graphics.md#mixing-colors).
- `mask` умножает альфа-канал с помощью текстуры-маски того же размера (`channel="alpha"` или `"luma"`), `with_alpha` заменяет альфа-канал, а `cutout` создаёт бинарную альфу.
- `composite` накладывает текстуру любого размера со знаковым смещением в пикселях и обрезает её по границам базовой текстуры.
- `draw` запекает двумерный снимок `Element` с помощью WebGPU-рендерера Ebi (используйте растровые изображения или фигуры Ebi вместо SVG и задавайте явный `size` для `ShaderTexture`):

```ebi
let mask = Texture(size=[96,96]).draw(
    <Box w-54 h-54 rounded-full fill="white" x_align={Align.Center} y_align={Align.Center}/>
)
let accent = Texture(size=[24,24], fill=Color("orange3")).with_alpha(alpha=0.8)
let layered = pattern.mask(mask=mask).composite(over=accent, at=[56,56])
```

Все методы `Texture` возвращают неизменяемые значения и принимают сигналы. Отображение изображений, SVG, видео, элементов `<QrCode>` и послойных GPU-эффектов `Effect` описано в разделе [«Изображения и видео»](../elements/media.md).
