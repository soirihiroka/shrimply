# Анимация

Ebi размещает анимации во времени так же, как [Box](layout.md) размещает элементы в пространстве. `Animation` планирует выполнение своих дочерних элементов. Его атрибуты `gap`, `padding` и `margin` принимают значения длительности, например `250ms`, тогда как фигуры по-прежнему используют пункты или проценты для задания положения.

```ebi-demo-open
fn caption(x: Percent, title: String): Element {
    return <Text font_size={12pt} font_weight={650} fill="light1" position={[x, 37%]}
        x_align={Align.Center} y_align={Align.Center}>{title}</Text>
}

let rise = [0%, -44%]
let fall = [0%, 44%]

fn bob(item: Element, leg: Duration): Animation {
    return <Animation flow="sequence">
        {item.shift(rise, duration=leg, ease="smootherstep")}
        {item.shift(fall, duration=leg, ease="smootherstep")}
    </Animation>
}

fn square(x: Percent, color: Color): Element {
    return <Box w-32 h-32 rounded-6 fill={color} position={[x, 16%]}
        x_align={Align.Center} y_align={Align.Center} />
}

let blue = square(-33%, Color("blue3"))
let violet = square(-11%, Color("purple3"))
let orange = square(11%, Color("orange2"))
let green = square(33%, Color("green3"))

<Animation>
    {caption(-33%, "Parallel")}
    {caption(-11%, "Sequence")}
    {caption(11%, "Offset")}
    {caption(33%, "Repeat")}
    {blue}{violet}{orange}{green}
</Animation>

<Animation duration={3s}>
    <Animation flow="parallel">
        {bob(blue, 950ms)}
        {blue.rotate_to(180deg, duration=1.9s, ease="linear")}
    </Animation>
    <Animation flow="sequence" padding={150ms} gap={180ms}>
        {violet.shift(rise, duration=650ms, ease="smootherstep")}
        <Animation margin_start={150ms}>
            {violet.rotate_to(180deg, duration=650ms, ease="linear")}
        </Animation>
        {violet.shift(fall, duration=650ms, ease="smootherstep")}
    </Animation>
    <Animation position_mode="absolute" offset={750ms}>
        {bob(orange, 650ms)}
    </Animation>
    {bob(green, 350ms).repeat(4)}
</Animation>
```


## Поток и интервалы

| Управление | Влияние на таймлайн |
| --- | --- |
| `flow="parallel"` | По умолчанию дочерние элементы выполняются одновременно. У каждого своя длительность. Группа с автоматическим размером занимает время самого длинного элемента в потоке плюс собственный `padding`. |
| `flow="sequence"` | Дочерние элементы воспроизводятся по очереди. Операторы анимации верхнего уровня также воспроизводятся по очереди. |
| `gap` | Вставляет паузу между соседними дочерними элементами в последовательности. |
| `stagger={150ms}` | В параллельном потоке добавляет 150ms к задержке старта каждого следующего дочернего элемента. Абсолютные элементы сохраняют собственное время и не учитываются в задержке. |
| `padding`, `padding_start`, `padding_end` | Резервируют время в начале и в конце группы. `padding` задаёт оба края, а атрибуты отдельных сторон могут переопределять его. |
| `margin`, `margin_start`, `margin_end` | Резервируют время вокруг дочернего элемента в потоке родителя. `margin` задаёт оба края. |
| `wait(500ms)` | Добавляет явную паузу как дочерний элемент или оператор верхнего уровня. |
| `wait_until("reveal", at=2s)` | Удерживает текущую сцену до двух секунд от начала источника Ebi. |


### Синхронизация с озвучкой

Используйте `wait_until` непосредственно во входном скрипте, по одному разу для каждого уникального строкового имени. Метка (cue) должна располагаться не раньше окончания предыдущей анимации. Следующее действие начинается с этой метки, поэтому изменение более ранней паузы оставляет последующие метки на заданных местах.

```ebi-scene
scenes/cues.ebi
```

В Shrimply перетащите имя вдоль нижней границы клипа Ebi, чтобы изменить его время для этого клипа. Маркер привязывается к кадру проекта и остаётся в пределах доступных пауз. Отпустите, чтобы сохранить одно изменение, или отмените, чтобы вернуть прежнее время. На краях приоритет имеют маркеры обрезки клипа. Подписи отображаются на исходном проходе верхнего уровня. Время также можно редактировать в инспекторе, в том числе когда подписи расположены слишком близко для отображения. CLI принимает переопределение длительности, например `--set cue.reveal='"3/2s"'`.

## Выравнивание действий в фиксированной длительности

Задайте группе атрибут `duration`, чтобы выделить для неё временное окно. Используйте `justify` для распределения свободного времени внутри этого окна после учёта `padding`, `gap` и `margin`. Каждый квадрат ниже имеет одинаковый подъём, возврат и трёхсекундное окно.

```ebi-demo-open
type Alignment = "start" | "center" | "end" | "between" | "around" | "evenly"

fn compare(x: Percent, mode: Alignment): Animation {
    let tile = <Box w-22 h-22 rounded-5 bg-blue3 position={[x, 20%]}
        x_align={Align.Center} y_align={Align.Center} />
    return <Animation>
        <Text font_size={10pt} fill="light1" position={[x, 39%]}
            x_align={Align.Center} y_align={Align.Center}>{mode}</Text>
        {tile}
        <Animation flow="sequence" duration={3s} justify={mode}>
            {tile.shift([0%, -50%], duration=550ms, ease="smootherstep")}
            {tile.shift([0%, 50%], duration=550ms, ease="smootherstep")}
        </Animation>
    </Animation>
}

<Animation>
    {compare(-40%, "start")}
    {compare(-24%, "center")}
    {compare(-8%, "end")}
    {compare(8%, "between")}
    {compare(24%, "around")}
    {compare(40%, "evenly")}
</Animation>
```

- `start`, `center` и `end` размещают последовательность как единый блок. В параллельном потоке `center` и `end` выравнивают каждый дочерний элемент относительно окна по отдельности.
- `between` помещает всё свободное время между движениями, поэтому этот квадрат дольше всего остаётся в верхней точке.
- `around` выделяет внешним краям вдвое меньше свободного времени, чем промежутку между движениями. `evenly` распределяет свободное время по всем промежуткам поровну.

## Размер, смещение и обрезка группы

| Управление | Влияние на таймлайн |
| --- | --- |
| `duration="auto"` | Значение по умолчанию. Измеряет дочерние элементы группы, находящиеся в потоке. |
| `duration="match_parent"` | Использует длительность содержимого ограниченного родителя за вычетом его `padding` и `margin` дочернего элемента. Задайте родителю фиксированную длительность или длительность, вычисляемую от его собственного родителя. |
| `offset` | Сдвигает запуск дочернего элемента раньше или позже относительно запланированного начала. Относительный дочерний элемент сохраняет своё исходное место в последовательности. |
| `position_mode="absolute"` | Размещает дочерний элемент от начала содержимого родителя с учётом его `offset` и начального `margin`. В потоке родителя он занимает ноль времени. |
| `overflow="hidden"` | Значение по умолчанию. Обрезает дочерние действия по границам окна группы. Обрезанное движение сохраняет значение, которого оно достигло на границе. |
| `overflow="visible"` | Позволяет дочерним элементам продолжаться за пределами окна группы в рамках любых охватывающих ограничений времени. |


```ebi-demo-open
fn marker(x: Percent, color: Color): Element {
    return <Box w-30 h-30 rounded-6 fill={color} position={[x, 18%]}
        x_align={Align.Center} y_align={Align.Center} />
}

fn caption(x: Percent, title: String): Element {
    return <Text font_size={12pt} fill="light1" position={[x, 39%]}
        x_align={Align.Center} y_align={Align.Center}>{title}</Text>
}

let blue = marker(-33%, Color("blue3"))
let purple = marker(-11%, Color("purple3"))
let orange = marker(11%, Color("orange2"))
let green = marker(33%, Color("green3"))
let rise = [0%, -46%]
let fall = [0%, 46%]

fn round_trip(item: Element, clipping: "hidden" | "visible"): Animation {
    return <Animation flow="sequence" duration={1.5s} overflow={clipping}>
        {item.shift(rise, duration=1s, ease="linear")}
        {item.shift(fall, duration=1s, ease="linear")}
    </Animation>
}

<Animation>
    {caption(-33%, "Fill time")}
    {caption(-11%, "Start early")}
    {caption(11%, "Clip")}
    {caption(33%, "Overflow")}
    {blue}{purple}{orange}{green}
</Animation>

<Animation duration={3s} padding={250ms}>
    <Animation duration="match_parent" target={blue}>
        <MoveTo to={Curve(points=[[-33%, 18%], [-33%, -28%], [-33%, 18%]])}
            duration="match_parent" ease="linear" />
    </Animation>
    <Animation flow="sequence" padding_start={250ms} gap={150ms}>
        <Animation offset={-250ms}>
            {purple.shift(rise, duration=750ms, ease="linear")}
        </Animation>
        {purple.shift(fall, duration=750ms, ease="linear")}
    </Animation>
    {round_trip(orange, "hidden")}
    {round_trip(green, "visible")}
</Animation>
```

## Повторное использование и повторение плана

Присвойте `Animation` переменной или верните его из функции, а затем разместите там, где оно должно воспроизводиться. В демонстрации `bob` возвращает последовательность. `bob(green, 350ms).repeat(4)` воспроизводит её четыре раза одновременно с другими объектами. Используйте `.repeat(forever)` для положительного конечного цикла, который продолжает повторяться. Фиксированное охватывающее окно может обрезать бесконечный цикл. Используйте `wait(forever)`, чтобы удерживать текущий кадр неограниченно долго.

## Методы анимации

Вызывайте эти методы на элементе или списке элементов. Действие отображает целевой объект при запуске. Чтобы показать визуальный элемент раньше, поместите его имя или XML непосредственно в скрипт или как дочерний элемент `Animation`. При необходимости задайте `duration` и `ease`. Длительность по умолчанию — `300ms`. Для движения по умолчанию используется `"spring"`, а для затухания, заливки и появления — `"smootherstep"`.

| Метод | Эффект |
| --- | --- |
| `move_to([x, y])`, `shift([dx, dy])` | Задать положение или добавить смещение. Используйте единицы длины или проценты. |
| `rotate_to(angle)`, `scale_to(number)` | Повернуть или масштабировать. `Box` вращается вокруг центра своего вычисленного прямоугольника макета. |
| `transform_to(to)` | Превращает фигуру в целевую, сохраняя идентичность получателя. |
| `transform_from_copy(from)` | Анимирует получателя из копии источника, оставляя источник на месте. |
| `fill_to(color)` | Изменить заливку. |
| `fade_in()`, `fade_out()` | Анимировать непрозрачность. |
| `create()`, `uncreate()` | Нарисовать или стереть векторный контур. |
| `write()`, `unwrite()` | Обвести и залить или стереть контур. |
| `grow_from_center()`, `shrink_to_center()` | Масштабировать центрированный неповернутый элемент фиксированного размера. |
| `expand_x(origin=50%)`, `stretch_x_to(number, origin=50%)` | Раскрыть или масштабировать по горизонтали от заданной точки отсчёта. |
| `ripple(origin=[0.5, 0.5], tint=..., grain=1)` | Воспроизводит краткую волну нажатия по `Box` (`[0, 0]` — верхний левый угол, `[1, 1]` — нижний правый; длительность по умолчанию `825ms`). |

Используйте `animate(input, to=value, duration=1s)` для изменения [изменяемой переменной](variables.md). Передайте `curve=` для анимации по [ключевым кадрам](types/curves.md).

### XML-теги анимации

У каждого метода анимации элемента также есть соответствующий тег с заглавной буквы (например, `<MoveTo>`, `<Shift>`, `<RotateTo>`, `<ScaleTo>`, `<FadeIn>`, `<FadeOut>`, `<FillTo>`, `<Create>`, `<Write>`, `<TransformTo>` и `<Ripple>`), который наследует `target={element}` от окружающей группы `<Animation target={...}>` (как в примере `duration="match_parent"` выше).

### Преобразование фигур

```ebi-scene
scenes/transform.ebi
```


Передайте списки одинаковой длины, чтобы преобразовать несколько фигур одновременно. Сопоставление выполняется по порядку элементов в списках. При `match_shapes=true` сначала сопоставляется одинаковая локальная геометрия без учёта положения, поворота, масштаба и цвета, а оставшиеся фигуры сопоставляются по порядку.

Используйте статические элементы `Path` или пустые элементы `Box` с фиксированными размерами и сплошной заливкой. Сопоставляйте незамкнутые обводки с незамкнутыми, замкнутые с замкнутыми, а залитые фигуры с залитыми. Используйте одинаковые родительские координаты, выравнивание, стиль обводки, рамку, эффекты, растяжение и проявление для каждой пары. Для центрированного контура задайте оба выравнивания Box как `Align.Center`. Внутренние отступы, обрезку и материалы оставьте на внешнем Box. Преобразование одновременно управляет формой, положением, поворотом, масштабом, заливкой и непрозрачностью.

## Визуальные проверки

Используйте `assert(inside_canvas(card), at=1s)`, чтобы выявить элемент, вышедший за пределы холста. Другие отношения включают `above`, `below`, `left_of`, `right_of`, `contains`, `overlaps`, `disjoint` и `touches`. Например, `always(one.above(two))` проверяет всю анимацию целиком.
