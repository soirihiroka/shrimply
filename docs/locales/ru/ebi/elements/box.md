# Box и компоновка

```ebi-demo-open
fn tiles(): List<Element> {
    return [
        <Box w-26 h-full shrink-0 rounded-5 bg-blue3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-purple3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-orange3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-green3/>,
    ]
}

let row_count = 4
let label_height = 15pt
let section_gap = 5pt

fn caption(label: String): Element {
    return <Text text-sm height={label_height} fill="light1">{label}</Text>
}

mut compression = 0
sig row_width = 100% - 42% * compression
sig row_height = 32pt - 6pt * compression
sig column_width = 100% - 18% * compression
sig column_height = row_count * row_height + (row_count - 1) * (label_height + 2 * section_gap)

<Box w-94% h-244 p-10 gap-12 flex-row items-start rounded-xl bg-dark4
    x_align={Align.Center} y_align={Align.Center}>
    <Box w-70% shrink-0 flex-col gap={section_gap}>
        {caption("Fixed gap")}
        <Box width={row_width} height={row_height} p-6 flex-row gap-10 items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Space between")}
        <Box width={row_width} height={row_height} p-6 flex-row justify-between items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Space around")}
        <Box width={row_width} height={row_height} p-6 flex-row justify-around items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Row growth")}
        <Box width={row_width} height={row_height} p-6 gap-10 flex-row rounded-8 bg-dark3>
            <Box w-26 h-full shrink-0 rounded-5 bg-blue3/>
            <Box basis-48 grow h-full rounded-5 bg-purple3/>
            <Box basis-52 flex_grow={2} h-full rounded-5 bg-orange3/>
            <Box w-26 h-full shrink-0 rounded-5 bg-green3/>
        </Box>
    </Box>
    <Box grow flex-col gap={section_gap}>
        {caption("Column growth")}
        <Box width={column_width} height={column_height} p-6 gap-6 flex-col items-center rounded-8 bg-dark3>
            <Box w-26 h-18 shrink-0 rounded-5 bg-blue3/>
            <Box w-26 basis-60 grow rounded-5 bg-purple3/>
            <Box w-26 basis-60 flex_grow={2} rounded-5 bg-orange3/>
            <Box w-26 h-18 shrink-0 rounded-5 bg-green3/>
        </Box>
    </Box>
</Box>

wait(450ms)
animate(compression, to=1, duration=1100ms, ease="smootherstep")
wait(450ms)
animate(compression, to=0, duration=1100ms, ease="smootherstep")
```

При изменении размеров блоков `gap-10` сохраняет отступ в 10 пунктов между плитками первого ряда. `justify-between` распределяет доступное пространство между плитками. При использовании `justify-around` внешние отступы вдвое уже зазоров между плитками.

В примерах с ростом синяя и зелёная плитки сохраняют размер вдоль главной оси благодаря `shrink-0`. Фиолетовая и оранжевая плитки начинают с размеров `basis-*` и сжимаются при нехватке места. Когда есть место для роста, оранжевая плитка забирает вдвое больше дополнительного пространства, чем фиолетовая. Это изменяет ширину в ряду и высоту в столбце.

Используйте [Анимацию](../animation.md), чтобы задавать расписание воспроизведения действий. Для промежутков и отступов в ней используются длительности.

## Размещение дочерних элементов

По умолчанию `Box` прозрачен и располагает дочерние элементы вертикально. Обычный `Box` занимает всю доступную ширину, а его высота определяется дочерними элементами. Используйте `flex-row` для горизонтального потока или `flex-col` для вертикального flex-потока. Flex-контейнер без явно заданной ширины подстраивается под содержимое в пределах доступной ширины. Добавьте `w-full`, чтобы занять всё это пространство.

| Полезные атрибуты | Эффект |
| --- | --- |
| `gap-8`, `p-16` | Добавляют пространство между дочерними элементами или вокруг содержимого. |
| `items-start`, `items-center`, `items-end` | Выравнивают дочерние элементы поперёк потока. |
| `justify-start`, `justify-center`, `justify-end`, `justify-between`, `justify-around` | Распределяют дочерние элементы вдоль потока. |
| `grow`, `shrink`, `basis-80` | Управляют тем, как дочерний элемент использует доступное пространство. |
| `flex-wrap` | Начинает новый ряд или столбец, когда дочерним элементам не хватает места. |

## Размеры и позиционирование элементов

```ebi-demo-open
fn tile(width: Length, color: Color): Element {
    return <Box width={width} h-26 shrink-0 rounded-5 fill={color}/>
}

mut wrap_width = 100%

<Box w-94% p-12 gap-7 flex-col items-start rounded-xl bg-dark4
    x_align={Align.Center} y_align={Align.Center}>
    <Text text-sm fill="light1">Fixed, growing, and percentage widths</Text>
    <Box w-full h-42 p-6 gap-6 flex-row rounded-8 bg-dark3>
        <Box w-66 h-full shrink-0 rounded-5 bg-blue4 flex-row items-center justify-center>
            <Text text-sm fill="light1">66pt</Text>
        </Box>
        <Box basis-48 grow h-full rounded-5 bg-purple4 flex-row items-center justify-center>
            <Text text-sm fill="light1">Grow</Text>
        </Box>
        <Box w-28% h-full rounded-5 bg-green5 flex-row items-center justify-center>
            <Text text-sm fill="light1">28%</Text>
        </Box>
    </Box>
    <Text text-sm fill="light1">Wrapping fixed-width tiles</Text>
    <Box width={wrap_width} p-6 gap-6 flex-row flex-wrap rounded-8 bg-dark3>
        {tile(50pt, Color("blue3"))}
        {tile(66pt, Color("purple3"))}
        {tile(42pt, Color("orange3"))}
        {tile(58pt, Color("green3"))}
        {tile(46pt, Color("red3"))}
        {tile(62pt, Color("yellow3"))}
    </Box>
</Box>

wait(600ms)
animate(wrap_width, to=55%, duration=900ms, ease="smootherstep")
wait(600ms)
animate(wrap_width, to=100%, duration=900ms, ease="smootherstep")
```

Первая плитка сохраняет ширину 66 пунктов. Вторая начинается с базового размера 48 пунктов и расширяется, занимая свободное место. Третья начинается с 28% ширины содержимого ряда. Во втором ряду `flex-wrap` переносит плитки на новые строки по мере сужения контейнера.

Используйте `w-240` или `h-100`, чтобы задать размер в пунктах. Как и в Tailwind, `w-full` — это сокращение для `width={100%}`. Оно берёт ширину содержимого родителя после вычета внутренних отступов либо ширину холста для элемента верхнего уровня. Внутри flex-ряда элемент может сжиматься, чтобы делить место с соседними элементами. Используйте `shrink-0`, если элемент должен сохранять полную ширину.

Используйте `width={60%}` для других процентных значений или `h-full`, чтобы заполнить заданную высоту родителя. Явно заданные атрибуты переопределяют утилитарные классы.

Используйте `x_align={Align.Center}` или `y_align={Align.End}` для выравнивания самого элемента. `position={[x, y]}` смещает его. Дочерний элемент с `absolute` может перекрывать соседние элементы, не занимая места в потоке. Информацию об обрезаемых прокручиваемых контейнерах см. в разделе [Прокрутка](#scrolling).

## Материалы поверхности

`Box` принимает атрибут `material` наряду с обычными атрибутами компоновки. `corner_style="continuous"` смягчает переход от каждой прямой грани к скруглению угла.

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
let glass = Material.glass(blur = 4pt, refraction = 14pt, tint = Color("yellow1").alpha(24%))
let press_example = <Box w-full h-108 rounded-18 corner_style="continuous" fill="purple5"/>
let highlight = sheen(sweep = sweep, shade = Color("dark4"), shine = Color("blue1"))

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
        <Text text-sm fill="light1">Press ripple</Text>
        {press_example}
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Shader</Text>
        <Box w-full h-108 rounded-18 corner_style="continuous" material={Material.shader(shader = highlight)}/>
    </Box>
</Box>

<Animation flow="parallel">
    {press_example.ripple(tint = Color("purple1").alpha(85%), origin = [0.27, 0.58], grain = 0.65)}
    {animate(progress, to = 1, duration = 1.8s, ease = "linear")}
</Animation>
wait(350ms)
```

- `Material.glass` берёт выборку из ранее отрисованного содержимого того же слоя. Материал преломляет и размывает фон. Подсвеченная кромка и более тёмная фаска реагируют на яркость тонированного фона. Задайте `blur` как стандартное отклонение гауссова размытия в пунктах, а `refraction` — как максимальное преломление в пунктах. Изменяйте альфа-канал оттенка, чтобы регулировать его интенсивность.
- `Material.shader` запускает функцию GPU непосредственно на поверхности блока. Привязанный аргумент `sig` обновляет шейдер по мере изменения сигнала. Поля `ShaderContext` описаны в разделе [Функции GPU](../functions.md#gpu-functions).

### Бумага

`Material.paper` отображает тонкие волокна и лёгкий градиентный шум на гладком листе. Задайте `color` для базового тона листа, `grain` от 0 до 1 для выраженности текстуры и `scale` от 0.01 до 100 для масштаба текстуры. Фактура перемещается и поворачивается вместе с блоком.

Задайте целое число для `seed`, чтобы получить воспроизводимый узор. Дробные значения `seed` смешивают соседние узоры. Синий лист бумаги ниже анимирует `seed` от 0 до 2 и обратно.

```ebi-demo-open
let white = Material.paper()
let blue = Color("blue1")
mut seed = 0
sig blue_paper = Material.paper(color = blue, seed = seed)

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Paper</Text>
        <Box w-full h-144 rounded-4 material={white}/>
    </Box>
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Blue paper</Text>
        <Box w-full h-144 rounded-4 material={blue_paper}/>
    </Box>
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Eggshell</Text>
        <Box w-full h-144 rounded-4 material={Material.eggshell(color = blue)}/>
    </Box>
</Box>

animate(seed, to = 2, duration = 3s, ease = "linear")
animate(seed, to = 0, duration = 3s, ease = "linear")
```

### Яичная скорлупа

`Material.eggshell` придаёт поверхности мелкую зернистую фактуру с мягкими тональными перепадами под зерном. Правый образец использует тот же синий цвет, что и бумага рядом с ним. Материал `eggshell` принимает те же параметры `color`, `grain` и `scale`.

### Мрамор

`Material.marble` рисует камень с мягкими прожилками. По умолчанию `color` и `vein` соответствуют цветам Adwaita `light1` и `light5`. `contrast` задаёт выраженность прожилок от 0 до 1 и по умолчанию равен 0.35. `scale` задаёт размер узора от 0.01 до 100: при больших значениях промежутки между прожилками шире. Прожилки остаются привязанными к блоку при его перемещении или повороте.

```ebi-demo-open
let cool = Material.marble(color = Color("blue1"), vein = Color("blue5"), contrast = 0.65)

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Marble</Text>
        <Box w-full h-128 rounded-8 material={Material.marble()}/>
    </Box>
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Blue marble</Text>
        <Box w-full h-128 rounded-8 material={cool}/>
    </Box>
</Box>
```

### Штриховка

`Material.hatches` рисует поверх заливки блока перекрывающиеся пучки тонких чернильных штрихов. По умолчанию на каждые 100 пунктов приходится 50 штрихов толщиной 0.45 пункта с направлениями около `45deg`. Изменяйте `density` для настройки плотности, `width` для толщины и `length` для масштабирования длины пучков. `roughness` варьирует направление штрихов от 0 до 1. Задайте `crosshatch = false` для одного направления штриховки.

```ebi-demo-open
let ink = Color("dark4").alpha(72%)
<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Crosshatch</Text>
        <Box w-full h-128 rounded-8 fill="light2" material={Material.hatches(color = ink)}/>
    </Box>
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">One main angle</Text>
        <Box w-full h-128 rounded-8 fill="light2"
            material={Material.hatches(color = ink, crosshatch = false)}/>
    </Box>
</Box>
```

## Эффект ряби

`box.ripple()` воспроизводит кратковременную волну нажатия поверх блока. Она начинается из точки `origin`, которая по умолчанию находится в центре. Используйте `[0, 0]` для левого верхнего угла или `[1, 1]` для правого нижнего. Задайте `tint`, чтобы изменить цвет, и `grain=0`, чтобы убрать искры по краям.

По умолчанию эффект длится `825ms` с кривой нажатия `fast_out_slow_in` в стиле Android и линейным затуханием. Задайте `duration`, чтобы масштабировать обе фазы, или передайте `ease`, чтобы управлять волной на протяжении всего эффекта. В качестве функции плавности можно указать имя, например `"linear"`, или скалярную [кривую](../types/curves.md), отображающую нормализованное время в прогресс волны от 0 до 1.

## Прокрутка

Задайте `overflow` (или `overflow_x` и `overflow_y`) для `Box`, чтобы обрезать дочерние элементы и анимировать позицию прокрутки:

- `"auto"` — показывать полосу прокрутки при переполнении содержимого
- `"scroll"` — всегда показывать полосу прокрутки
- `"hidden"` — обрезать содержимое и прокручивать программно
- `"visible"` — позволять дочерним элементам выходить за пределы блока (для обеих осей должно быть задано `"visible"`)

```ebi-demo-open
fn Row(label: String, color: String): Element {
    return <Box shrink-0 p-12 rounded-lg fill={Color(color)}>
        <Text text-lg>{label}</Text>
    </Box>
}

let viewport = <Box w-54% h-52% flex-col p-10 gap-8 rounded-xl bg-card_bg_dark
    overflow-y-auto x_align={Align.Center} y_align={Align.Center}>
    {Row("01 · Start", "blue4")}
    {Row("02 · Keep going", "purple4")}
    {Row("03 · Almost there", "green5")}
    {Row("04 · End", "orange5")}
</Box>
viewport
wait(400ms)
viewport.scroll_to(y=100%, duration=1.3s, ease="smootherstep")
wait(400ms)
viewport.scroll_to(y=0%, duration=1.3s, ease="smootherstep")
```

```ebi-signature
view.scroll_to(
    to?: List<Length, 2> | List<Percent, 2>,
    x?: Length | Percent, y?: Length | Percent,
    line?: Number, range?: CodeRange,
    align: "nearest" | "start" | "center" | "end" = "nearest",
    duration: Duration = 300ms, ease: Easing = "spring"
): Animation
```

Используйте `to` для обеих осей, `x` или `y` для одной оси, либо `line` / `range` совместно с [Code](../code.md) (нумерация строк начинается с 1). Задайте `scroll={offset}` у нескольких представлений и анимируйте `offset` с помощью `animate(...)`, чтобы прокручивать их синхронно.
