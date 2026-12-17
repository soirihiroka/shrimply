# Материалы и эффекты

Придайте элементу [`Box`](../layout.md) физическую или процедурную фактуру с помощью `material=...`,
или добавьте к визуальным слоям постобработку пикселей на GPU через `effects=[...]`.

## Материалы поверхности

`Box` принимает один `Material` наряду со своими атрибутами компоновки и скругления углов
(используйте `corner_style="continuous"` для плавных углов в форме сквиркла):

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

| Материал | Параметры и поведение |
| --- | --- |
| `Material.glass(blur?, refraction?, tint?)` | Преломляет и размывает предыдущую отрисовку в том же слое, добавляя подсвеченный край и фаску, реагирующие на яркость фона (`blur` и `refraction` задаются в пунктах; альфа-канал `tint` задаёт силу оттенка). |
| `Material.paper(color?, grain?, scale?, seed?)` | Тонкие волокна и мягкий градиентный шум (`grain` в диапазоне `0..1`, `scale` в `0.01..100`). Целочисленные `seed` повторяются детерминированно; дробные `seed` плавно переходят между соседними узорами. |
| `Material.eggshell(color?, grain?, scale?)` | Матовая мелкозернистая поверхность с мягкими тональными перепадами под зерном; разделяет параметры `color`, `grain` и `scale` с `paper`. |
| `Material.marble(color?, vein?, contrast?, scale?)` | Камень с мягкими прожилками (`color` и `vein` по умолчанию `light1` и `light5`; `contrast` в `0..1`, по умолчанию `0.35`; `scale` в `0.01..100`). |
| `Material.hatches(color?, density?, angle?, width?, crosshatch?, length?, roughness?)` | Перекрывающиеся пучки тушевых штрихов поверх `fill` контейнера (по умолчанию: `50` штрихов на 100pt, толщина `0.45pt`, угол около `45deg`; `roughness` в `0..1`; `crosshatch=false` оставляет одно основное направление). |
| `Material.shader(shader)` | Вычисляет [2D-пиксельный шейдер](shaders.md#2d-pixel-shaders) (`ShaderContext -> Color`) по поверхности контейнера и обновляется в реальном времени при изменении связанных аргументов `sig`. |

### Бумага, яичная скорлупа и штриховка

Фактуры поверхности остаются привязанными к своему `Box` при его перемещении или повороте:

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

## Пиксельные эффекты GPU

Передайте до восьми значений `Effect` в `effects=[...]` для [`Image`](../elements/media.md),
[`Video`](../elements/media.md#video), `Box` с `Material` или целого слоя
[`Scene3D`](../elements/scenes.md#3d-scenes-and-geometry). Эффекты выполняются на GPU
в порядке перечисления и принимают живые сигналы:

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

| Эффект | Параметры |
| --- | --- |
| `Effect.color_correction(...)` | `exposure` (ступени экспозиции, по умолчанию `0`), `gamma` (`1`), `temperature`, `tint`, `brightness`, `contrast`, `hue` (`Angle`, `0deg`), `saturation` (`1`), `value` (`1`). |
| `Effect.invert(amount=1)` | Смешивает изображение с инвертированными каналами RGB (`0..1`). |
| `Effect.posterize(levels=6)` | Квантует цветовые каналы в дискретные уровни. |
| `Effect.duotone(shadow, highlight)` | Отображает яркость между двумя крайними значениями `Color`. |
| `Effect.threshold(threshold=0.5, low, high)` | Разделяет пиксели по порогу яркости на цвета `low` и `high`. |
| `Effect.channel_mixer(red, green, blue)` | Переназначает выходные каналы RGB по спискам из 3 весов `[r, g, b]`. |
