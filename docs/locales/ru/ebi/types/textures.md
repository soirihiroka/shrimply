# Текстуры

`Texture` — это неизменяемый двумерный буфер пикселей, который можно создать из кода, загрузить по локальному пути или URL, сгенерировать на GPU с помощью [GPU-функции](../functions.md#gpu-functions), реактивно обработать с использованием сигналов и отобразить в элементе [`Image`](../elements/media.md).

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

Оба изображения используют одну и ту же базовую текстуру, в то время как сигнал `hue` обновляет только правую копию.

## Создание и загрузка текстур

```ebi-signature
read<Texture>(path: String): Texture
Texture(size: List<Number, 2>, pixels?: List<Color>, fill?: Color): Texture
```

`read<Texture>` принимает либо путь относительно файла `.ebi` (например, `"images/earth.jpg"`), либо HTTPS-URL (в браузере сервер должен разрешать CORS). Удалённые растровые изображения используют тот же ограниченный кэш в памяти на сессию, что и остальные вызовы `read`.

Поддерживаемые растровые форматы: PNG, JPEG, AVIF, WebP, HEIF/HEIC, JPEG XL, GIF, BMP, TIFF, ICO, Radiance HDR, OpenEXR, DDS, Netpbm (PBM, PGM, PPM, PAM), Farbfeld и TGA. Для анимированных изображений загружается кадр по умолчанию или первый кадр.

Размеры текстуры задаются целым числом пикселей до 4096 по каждой оси (в пределах ограничений хоста). Передайте `pixels` в построчном порядке или `fill` для сплошного цвета (по умолчанию прозрачного).

```ebi
let photo = read<Texture>("images/earth.jpg")
<Image src={photo.grayscale()} width={170pt} height={170pt} fit="cover" rounded-lg/>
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

`sample` использует нормализованные координаты с началом `[0, 0]` в левом верхнем углу и выполняет билинейную интерполяцию линейного RGBA с прямым альфа-каналом. HDR-изображения могут возвращать значения RGB больше 1. Задайте `repeat_x=true` для зацикливания через шов панорамы. Вертикальная координата ограничивается краем текстуры. Привяжите текстуры как параметры к [фрагментной функции меша](../elements/scene-3d.md#mesh-shaders), чтобы семплировать их на GPU. Фрагментная функция может использовать до четырёх различных текстур.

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
- `blend` требует одинаковых размеров и использует те же цветовые пространства, что и [`Color.mix`](colors.md#mix-two-colors).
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

Все методы `Texture` возвращают неизменяемые значения и принимают сигналы. Отображение изображений, SVG, видео и послойных GPU-эффектов `Effect` описано в разделе [«Изображения и видео»](../elements/media.md).
