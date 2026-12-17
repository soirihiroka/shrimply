# Компоновка

`Box` — это универсальный контейнер компоновки и скруглённый прямоугольник в Ebi. Он размещает дочерние элементы с помощью потока flexbox, обрезает и прокручивает переполняющееся содержимое, а также разделяет утилиты типографики, переполнения и размеров с разделами [Текст и шрифты](layout/text.md), [Код](code.md) и [Математика (TeX)](layout/tex.md).

О материалах поверхности (`Material.*`) и пиксельных GPU-эффектах (`Effect`) для контейнеров см. [Материалы и эффекты](graphics/materials-and-effects.md). Чтобы выстраивать действия во времени по той же модели потока, см. [Анимация](animation.md).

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


## Размещение дочерних элементов

Обычный `Box` прозрачен, занимает доступную ширину и укладывает дочерние элементы вертикально. Добавление `flex-row` (или `flex`) переключает на горизонтальный flex-поток, а `flex-col` — на вертикальный. Flex-контейнер без явно заданной ширины сжимается по содержимому; добавьте `w-full`, если он должен занимать всю ширину родителя.

| Утилита или атрибут | Эффект |
| --- | --- |
| `flex-row` (`flex`), `flex-col` | Горизонтальное или вертикальное направление flex (`flex_direction`). |
| `gap-8`, `p-16` | Промежуток между дочерними элементами (`gap`) или внутренний отступ (`padding`). |
| `items-start`, `items-center`, `items-end` | Выравнивание по поперечной оси (`align={Align.Center}`). |
| `justify-start`, `justify-center`, `justify-end`, `justify-between`, `justify-around` | Распределение по главной оси (`justify={Justify.SpaceBetween}`). |
| `grow`, `grow-0`, `shrink`, `shrink-0`, `basis-80`, `flex-1`, `flex-none` | Рост, сжатие и исходный размер вдоль главной оси (`flex_grow`, `flex_shrink`, `flex_basis`). |
| `flex-wrap` | Переносит дочерние элементы на дополнительные строки при нехватке места (`wrap=true`). |

## Размеры, выравнивание и позиционирование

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

- `w-240` и `h-100` задают размеры в пунктах. `w-full` и `h-full` растягиваются на `100%` области содержимого родителя (или холста на верхнем уровне); добавьте `shrink-0` в flex-строке, чтобы запретить сжатие. Процентные утилиты вроде `w-28%` также работают прямо в тегах.
- `x_align={Align.Center}` и `y_align={Align.End}` привязывают элемент внутри его слота, а `position={[x, y]}` смещает его на заданную длину или процент.
- `absolute` (`position_mode="absolute"`) накладывает элемент поверх других, не резервируя место в потоке родителя (по умолчанию `relative`).
- Вызовите `bg(Color("dark5"))` (в том числе с реактивным цветом `sig`), чтобы задать фоновый цвет сцены; используйте `bg(Color("transparent"))` для прозрачного наложения поверх нижних дорожек в Shrimply.

## Утилиты стилей

XML-теги принимают краткие атрибуты-утилиты, которые напрямую преобразуются в типизированные параметры элемента. Явные атрибуты `name={value}` всегда переопределяют значения утилит по умолчанию.

| Категория | Утилиты | Во что разворачиваются |
| --- | --- | --- |
| Пресеты поверхности | `card`, `raised`, `pill`, `suggested`, `destructive` | Преднастроенные `radius`, `fill` и `padding` (`card` = радиус и отступ 12pt на `card_bg_dark`; `pill` = полный радиус + отступ 8pt). |
| Радиус углов | `rounded-none`, `rounded-sm` (4pt), `rounded` (8pt), `rounded-lg` (12pt), `rounded-xl` (18pt), `rounded-full`, `rounded-N` | `radius` в пунктах (или `"full"`). Сочетайте с `corner_style="continuous"` у `Box` для скругления в стиле сквиркла. |
| Заливка и градиенты | `bg-COLOR`, `bg-linear-to-{t,tr,r,br,b,bl,l,tl}` + `from-*` / `via-*` / `to-*` | Сплошная `fill` или `LinearGradient`; см. [Цвета и градиенты](graphics.md#linear-gradients). |
| Границы | `border` (1pt), `border-N`, `border-COLOR` | `border_width` в пунктах и `border_color`. |
| Размеры и отступы | `w-N`, `w-N%`, `w-full`, `h-N`, `h-N%`, `h-full`, `basis-N`, `p-N`, `gap-N` | `width`, `height`, `flex_basis`, `padding` и `gap`. |
| Типографика | `text-sm` (12pt), `text-base` (16pt), `text-lg` (20pt), `text-xl` (24pt), `title` (32pt), `text-COLOR` | `font_size` и `fill` текста; см. [Текст и шрифты](layout/text.md). |
| Перенос и переполнение | `whitespace-*`, `wrap-*`, `overflow-*`, `overflow-x-*`, `overflow-y-*` | Правила переноса текста и обрезки при прокрутке. |

## Переполнение и прокрутка

Задайте `overflow` (или `overflow_x` и `overflow_y`) у `Box`, чтобы обрезать дочерние элементы и анимировать смещение прокрутки:

- `"auto"`: показывает полосу прокрутки при переполнении содержимого
- `"scroll"`: всегда показывает полосу прокрутки
- `"hidden"`: обрезает содержимое и позволяет прокручивать программно без полосы прокрутки
- `"visible"`: позволяет дочерним элементам выходить за границы блока (обе оси должны быть `"visible"`)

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

Передайте `to` для обеих осей, `x` или `y` для одной оси, либо `line` / `range` для блока [Код](code.md) (нумерация строк с 1). Привяжите `scroll={offset}` к нескольким областям и анимируйте `offset` через `animate(...)`, чтобы прокручивать их синхронно.

## Привязки и запросы компоновки

Используйте `Attach`, чтобы выноска, значок или подпись оставались привязанными к другому элементу при его перемещении, изменении размера или повороте:

```ebi-signature
Attach(
    target: Element,
    child: Element,
    at: List<Percent, 2> = [50%, 50%],
    origin: List<Percent, 2> = [50%, 50%],
    offset: List<Length, 2> = [0pt, 0pt]
): Element
```

`Attach(card, badge, at=[50%, 0%], origin=[50%, 100%], offset=[0pt, -6pt])` размещает нижний центр `badge` на 6 пунктов выше верхнего центра `card` по его выровненным по осям границам после компоновки и поворота (без учёта выходящих за пределы дочерних элементов) и монтирует оба элемента. Оставьте `child.position` нулевым и анимируйте `offset` для относительного движения. Интерактивный пример, сочетающий `Attach` с панорамирующей 2D-камерой, см. в разделе [2D- и 3D-сцены](elements/scenes.md#2d-scenes-and-cameras).

Чтобы получить статическую начальную геометрию компоновки до монтирования (без учёта дорожек анимации):

| Функция | Возвращает |
| --- | --- |
| `element_bounds(item, within=group)` | Точки `{min, max}` относительно центра холста. |
| `element_anchor(item, at=[50%, 50%], within=group)` | Точку процентной привязки на границах `item`. |
| `local_to_world(item, point, within=group)` | Переводит локальные координаты `item` (начало в верхнем левом углу для `Box`) в координаты холста. |
| `world_to_local(item, point, within=group)` | Обратное преобразование из координат холста в локальные координаты `item`. |

Если опустить `within`, компоновка `item` выполняется изолированно.
