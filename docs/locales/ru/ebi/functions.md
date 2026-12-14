# Функции

Задайте функции типизированные параметры и тип возвращаемого значения, а затем вызывайте её по имени или с помощью [синтаксиса XML-тегов](syntax.md#xml-tag-syntax).

```ebi-demo
fn double(value: Number): Number { return value * 2 }
double(21)
```

Обобщённые функции поддерживают значения параметров типа по умолчанию (`<T = Data>`) и ограничения (`<T: Numeric>`). Передавайте аргументы типа в порядке объявления или по имени, например `choose<Right = String>(...)`. Позиционные аргументы предшествуют именованным. Пропущенный аргумент типа всё равно может быть выведен автоматически или принять объявленное значение по умолчанию. Обобщённые псевдонимы типов также поддерживают именованные аргументы.

## Чистые функции и возможности

По умолчанию функции являются чистыми: они могут читать свои аргументы, неизменяемые внешние значения `let` и чистых помощников, а также изменять локальные временные переменные. Чтение или запись внешнего состояния, приём живых сигналов или выполнение внешнего чтения требуют явного указания возможностей в объявлении:

```ebi
let offset = 2
fn double(value: Number): Number { return value * 2 + offset }

mut count = 0
fn<ref> current_count(): Number { return count }
fn<mut, ref> increment(): Unit { count = count + 1 }
fn introduction(): Animation { return wait(2s) }
```

- `mut` разрешает изменяемые параметры и наблюдаемую запись.
- `sig` разрешает параметры живых сигналов и возвращаемые сигналы.
- `ref` разрешает чтение внешнего изменяемого или сигнального состояния либо внешних ресурсов.

Возможности являются частью типа функции (например, `fn (value: Number): Number` или `fn<ref> (): Number`), и вызывающая сторона должна разрешать все возможности, требуемые вызываемыми ею функциями. Логическая проверка `assert(condition, message=...)` и запросы данных только для чтения являются чистыми.

## Сигнальные параметры и возвращаемые значения

Обычный параметр считывает текущее значение в момент вызова. Пометьте параметр и тип возвращаемого значения модификатором `sig` (и выдайте функции возможность `<sig>`), чтобы значения оставались живыми:

```ebi
fn<sig> twice(sig value: Number): sig Number {
    return value * 2
}

mut count = 1
sig doubled = twice(count)
let saved = doubled
count = 2
assert(doubled == 4)
assert(saved == 2)
```

Параметр `sig` также принимает константы. Напишите `: sig List<Number>`, чтобы вернуть живой список.

## Анонимные функции

Анонимные функции используют тот же синтаксис типизированных параметров и возвращаемого значения и захватывают лексические привязки:

```ebi-demo
let double = fn (value: Number): Number { return value * 2 }
let answers = [1, 2, 3].map(fn (value: Number): Number {
    return double(value)
})
answers
```

## Частичное применение

Передайте один или несколько именованных аргументов функции с одной ветвью, оставив хотя бы один обязательный аргумент свободным, чтобы создать новую функцию для оставшихся параметров. Ebi немедленно проверяет типы связанных аргументов. Как только переданы все обязательные аргументы, Ebi вызывает функцию и подставляет значения по умолчанию для всех пропущенных необязательных параметров.

```ebi-demo
fn shift(value: Number, offset: Number): Number {
    return value + offset
}

let plus_two = shift(offset = 2)
let operations = { shift = plus_two }
let values = [1, 2, 3].map(operations.shift)
values
```

Обычные связанные аргументы считываются при создании частичной функции, тогда как связанные параметры `sig` остаются живыми. Частичные функции можно передавать как аргументы, возвращать, сохранять в записях или списках либо передавать в [функции GPU](#gpu-functions).

## Охраняемые ветви функций

Функция может объявлять несколько непересекающихся ветвей, выбираемых по строковым литералам или числовым уточнениям:

```ebi-demo
fn delay(time: "1s"): Duration { return 1s }
fn delay(time: "2s"): Duration { return 2s }

fn repetitions(count: Int < 1): Duration { return 0s }
fn repetitions(count: Int >= 1): Duration { return count * 1s }

delay("1s") + repetitions(3)
```

`Int` — это целочисленное уточнение типа `Number`. Сравнения требуют совпадающих единиц измерения (например, `Duration <= 1s`). Области определения ветвей должны быть доказуемо непересекающимися — пересекающиеся ветви приводят к ошибке компиляции, а не разрешаются по порядку в исходном коде.

## Документация функций

Разместите последовательные строки комментариев `#` или `##` непосредственно над объявлением функции, чтобы задокументировать её. Языковой сервер отображает сводку в формате Markdown при наведении, автодополнении и показе сигнатуры. Используйте `@param` для описания параметров, `@returns` для результата и `@example` для примеров:

```ebi
## Offset a position by the scene margin.
## @param position - The original horizontal position.
## @returns The position with the margin added.
fn inset(position: Length): Length { return position + 8pt }
```

Пишите отдельные документирующие комментарии над ветвями перегрузки, чтобы описать каждую из них.

## Функции GPU

Функция Ebi, принимающая `ctx: ShaderContext` и возвращающая `Color`, может выполняться на GPU для каждого текселя через `ShaderTexture` или `Material.shader`. Используйте [частичное применение](#partial-application), чтобы привязать uniform-переменные и живые параметры `sig` по имени:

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
let ripple_shader = rings(phase = phase, shadow = Color("dark4"), tint = Color("blue1"))
let plasma_shader = plasma(phase = phase)

<Box w-full h-full p-14 gap-10 flex-row fill="#11141D">
    <Box flex-1 h-full p-8 rounded-lg fill="#202638">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader = ripple_shader)}/>
    </Box>
    <Box flex-1 h-full p-8 rounded-lg fill="#302331">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader = plasma_shader)}/>
    </Box>
</Box>
animate(progress, to = 1, duration = 6s, ease = "linear")
```

### `ShaderContext` и поддерживаемое подмножество

- `ctx.u`, `ctx.v` и `ctx.uv` возвращают нормализованные координаты от левого верхнего угла.
- `ctx.resolution` возвращает размер текстуры в пикселях, `ctx.aspect` — отношение ширины к высоте, а `ctx.dpi` — DPI области просмотра.
- Связанные аргументы остаются статически типизированными; связанные параметры `sig` считываются на каждом кадре и автоматически обновляют текстуру на GPU.
- Пропустите `size` в `ShaderTexture`, чтобы соответствовать пиксельным размерам кадра `Image`, или передайте `size` для [текстуры](types/textures.md) с фиксированным разрешением.
- Поддерживаемые типы связанных входных данных: безразмерный `Number`, `Bool`, `Color` и числовые списки фиксированного размера.
- Поддерживаемые конструкции тела функции: арифметика, сравнения, `let`, `if`, `return`, индексирование константных списков, `Rgb`, литералы `Color`, чтение RGB-каналов, поддерживаемые математические функции и прямые вызовы чистых вспомогательных функций. Вычисления на GPU используют 32-битные числа с плавающей запятой; возвращайте нормализованные конечные цветовые каналы.

### Математика на CPU и GPU

Обычный код Ebi, а также текстурные, материальные, вершинные и фрагментные шейдеры используют общие скалярные и векторные операции. К скалярным операциям относятся `fract`, `lerp`, `smoothstep`, `clamp` и тригонометрические функции. К векторным операциям относятся `dot`, `norm`, `normalize` и `cross`. Для векторов в шейдерах используйте списки фиксированной длины от двух до четырёх чисел, а для `cross` — из трёх чисел. Нормализация нулевого вектора возвращает ноль.

Обе функции градиентного шума принимают двухэлементный `List<Number, 2>` и возвращают `[value, dx, dy]`, где `dx` и `dy` — аналитические частные производные по входным координатам. Их можно использовать как в обычном коде Ebi, так и в вершинных и фрагментных шейдерах сеток.

| Функция | Решётка и интерполяция |
| --- | --- |
| `perlin_noise([x, y])` | Улучшенный шум Перлина с квинтической интерполяцией на квадратной решётке. |
| `simplex_noise([x, y])` | Симплексный градиентный шум с радиальным затуханием на треугольной решётке. |

### Экспорт WGSL

Вызов `shader_wgsl(shader = ripple_shader)` возвращает сгенерированный исходный код вычислительного шейдера WGSL без запуска прохода на GPU. Хост WebGPU привязывает текстуру хранения RGBA8 к группе 0, привязке 0 и запускает рабочие группы размером 8×8. Привязка 1 — это доступный только для чтения упакованный буфер 32-битных чисел с плавающей запятой, начинающийся с DPI, за которым следуют связанные аргументы по смещениям, указанным в сгенерированном коде (`Bool` использует 0/1; `Color` использует прямые каналы sRGBA).
