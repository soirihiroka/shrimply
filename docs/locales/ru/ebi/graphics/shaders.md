# Шейдеры

Пишите типизированные функции Ebi, которые компилируются в шейдеры WebGPU для 2D-текстур,
материалов контейнеров и программируемых 3D-сеток, используя [частичное применение](../functions.md#partial-application)
для привязки констант и живых uniform-переменных `sig` по имени.

## 2D-пиксельные шейдеры

Любая чистая или `<sig>`-функция Ebi, принимающая `ctx: ShaderContext` и возвращающая
`Color`, может управлять `ShaderTexture(shader=...)` или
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

### `ShaderContext` и подмножество для шейдеров

- `ctx.u`, `ctx.v` и `ctx.uv` — нормализованные координаты в диапазоне `0..1`
  от верхнего левого угла; `ctx.resolution` — `[width, height]` в пикселях;
  `ctx.aspect` — `width / height`; `ctx.dpi` — DPI области просмотра.
- Опустите `size` в `ShaderTexture(shader=...)`, чтобы автоматически подстроиться
  под размер отображаемого [`Image`](../elements/media.md) в пикселях, или передайте
  `size=[w, h]`, чтобы запечь [`Texture`](textures.md) фиксированного размера.
- Безразмерные `Number`, `Bool`, `Color` и числовые списки `List` фиксированного размера.
  Связанные аргументы `sig` перевычисляются на каждом кадре.
- Арифметика, сравнения, `let`, `if`, `return`, индексация списков по константному индексу,
  `Rgb`, литералы `Color`, чтение каналов `.to_rgb()`, общие математические функции
  и вызовы чистых вспомогательных функций (вычисляются на GPU в 32-битных числах с плавающей точкой).
- `shader_wgsl(shader=ripple_shader)` возвращает строку исходного кода скомпилированного
  вычислительного шейдера WGSL без запуска GPU-прохода.

## Общие математические функции и шум для CPU и GPU

Обычные выражения Ebi и GPU-шейдеры разделяют скалярные операции (`fract`, `lerp`,
`smoothstep`, `clamp`, тригонометрия), векторные операции над числовыми списками из
2–4 элементов (`dot`, `norm`, `normalize` и 3-элементное векторное произведение `cross`,
где нормализация нулевого вектора возвращает ноль) и 2D-градиентный шум с аналитическими
производными:

| Функция | Возвращает | Решётка и интерполяция |
| --- | --- | --- |
| `perlin_noise([x, y])` | `[value, dx, dy]` | Улучшенный шум Перлина с квинтической интерполяцией на квадратной решётке. |
| `simplex_noise([x, y])` | `[value, dx, dy]` | Симплексный градиентный шум с радиальным спадом на треугольной решётке. |

## Шейдеры 3D-сеток

[`Mesh3D`](../elements/scenes.md#3d-scenes-and-geometry) поддерживает четыре необязательных
этапа GPU — как для смещения и затенения существующей сетки, так и для процедурной генерации
вершин и треугольников на GPU. Установите `opaque=true`, если вывод фрагмента всегда полностью
непрозрачен, чтобы пропустить проход прозрачности.

| Параметр `Mesh3D` | Параметр контекста | Тип возвращаемого значения | Назначение |
| --- | --- | --- | --- |
| `vertex` | `ctx: VertexContext` (`{position: List<Length, 3>, normal: List<Number, 3>}`) | `List<Length, 3>` или `{position: List<Length, 3>, varying: V}` | Смещение вершин в пространстве объекта и необязательная передача до 8 интерполируемых `varying`-компонент. |
| `fragment` | `ctx: FragmentContext` (`{position, normal, front_facing: Bool, pixel_size: Length}`) плюс необязательный `varying: V` | `Color` | Затенение каждого фрагмента; может привязывать до 4 аргументов [`Texture`](textures.md) и вызывать `tex.sample(uv, repeat_x=...)`. |
| `generate_vertex` (с `vertex_count`) | `ctx: MeshIndex` (`{index, vertex_count, triangle_count}`) | `MeshVertex` (`{position: List<Length, 3>, normal: List<Number, 3>}`) | Процедурное построение вершин сетки на GPU без загрузки списков вершин с CPU. |
| `generate_triangle` (с `triangle_count`) | `ctx: MeshIndex` (`{index, vertex_count, triangle_count}`) | `List<Number, 3>` | Выдача троек индексов вершин с нулевой базой `[i0, i1, i2]` на GPU. |

### Деформация вершин и фрагментов

```ebi-scene
../scenes/mesh_ball.ebi
```

### Процедурная генерация сетки на GPU (океан)

Процедурная сетка океана, сгенерированная на GPU с помощью `generate_vertex` и `generate_triangle`:

```ebi-scene
../scenes/mesh_shaders.ebi
```

[Исходный код сцены](../scenes/mesh_shaders.ebi) ·
[Kloppenheim 06 (Pure Sky) HDRI, CC0](https://polyhaven.com/a/kloppenheim_06_puresky) ·
[Crest](https://github.com/ivdstudios/crest-oceanrender) ·
[Октавы шума в Blender](https://docs.blender.org/manual/en/5.3/render/shader_nodes/textures/noise.html)
