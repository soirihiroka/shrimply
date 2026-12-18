# Фигуры и иконки

## Векторные контуры

Используйте `Path` для рисования ломаных линий, дуг окружности и замкнутых векторных фигур. Каждый сегмент начинается там, где закончился предыдущий: `{to = [x, y]}` рисует прямую линию, а `{center = [cx, cy], sweep = angle}` проводит дугу вокруг `center` (положительные углы направлены по часовой стрелке; `360deg` рисует полную окружность).

```ebi-demo-open
mut turn = 0.25

let ribbon = Path(
    position = [-145pt, 0pt],
    start = [-38pt, 34pt],
    segments = [
        { to = [-38pt, -12pt] },
        { center = [-19pt, -12pt], sweep = 180deg },
        { to = [0pt, 12pt] },
        { center = [19pt, 12pt], sweep = -180deg },
        { to = [38pt, -34pt] },
    ],
    width = 6pt,
    cap = "round",
    fill = LinearGradient(
        angle = 35deg,
        stops = [{ offset = 0, color = Color("blue2") }, { offset = 1, color = Color("green2") }]
    )
)

let arch = Path(
    position = [0pt, 0pt],
    start = [-32pt, 34pt],
    segments = [
        { to = [-32pt, -2pt] },
        { center = [0pt, -2pt], sweep = 180deg },
        { to = [32pt, 34pt] },
    ],
    closed = true,
    fill = LinearGradient(
        angle = 135deg,
        stops = [{ offset = 0, color = Color("purple2") }, { offset = 1, color = Color("purple4") }]
    )
)

let track = Path(
    position = [145pt, 0pt],
    start = [0pt, -36pt],
    segments = [{ center = [0pt, 0pt], sweep = 360deg }],
    closed = true,
    width = 6pt,
    fill = Color("dark2")
)
let sweep = Path(
    position = [145pt, 0pt],
    start = [0pt, -36pt],
    segments = [{ center = [0pt, 0pt], sweep = 360deg }, { center = [0pt, 0pt], sweep = 120deg }],
    width = 6pt,
    cap = "round",
    progress = turn,
    span = 0.25,
    fill = Color("orange3")
)

arch
track
sweep
<Animation>
    <Animation flow="sequence">
        {ribbon.create(duration = 1s)}
        {wait(400ms)}
        {ribbon.uncreate(duration = 1s)}
    </Animation>
    <Animation flow="sequence">
        {arch.scale_to(1.12, duration = 1.2s, ease = "smootherstep")}
        {arch.scale_to(1, duration = 1.2s, ease = "smootherstep")}
    </Animation>
    {animate(turn, to = 1, duration = 2.4s, ease = "linear")}
</Animation>
```

- Открытые контуры по умолчанию рисуются обводкой толщиной `1pt` (`width=1pt`). Замкнутые контуры (`closed=true`) соединяют конечную точку со `start` и заливают внутреннюю область, если не задана явная толщина обводки `width`.
- `cap` принимает `"butt"` (по умолчанию), `"round"` или `"square"`; `join` принимает `"round"` (по умолчанию), `"bevel"` или `"miter"`.
- Для любого `Path` с обводкой параметр `progress` (`0..1`, по умолчанию `1`) задаёт положение переднего конца как долю длины контура, а `span` (`0..1`, по умолчанию `1`) ограничивает видимый след позади него.
- Оформляйте контуры с помощью [цветов или линейных градиентов](../graphics.md) и анимируйте их [методами анимации](../animation.md#animation-methods), такими как `create()`, `write()` и `transform_to(...)`. Чтобы деформировать координатные сетки и ломаные с помощью 2D-функции отображения, см. [Деформируемые сетки и контуры](../charts/functions-and-data.md#deformable-grids-and-paths).

## Траектории движения

`TracedPath(marker, window=850ms)` рисует перемотываемый след за последний интервал `window` значений `marker.position` (по умолчанию `1s`). Добавляйте `marker` после следа, чтобы он отображался поверх него:

```ebi-scene
../scenes/traced_path.ebi
```

- Выровняйте маркер по центру (`x_align={Align.Center}`, `y_align={Align.Center}`), используйте координаты в пунктах для `position` и разместите оба элемента на верхнем уровне либо внутри одного `Box` фиксированного размера с `absolute` на маркере (не помещайте их внутрь реактивных списков `sig`).
- Увеличьте `samples` (по умолчанию `64`) для более крутых поворотов и настройте обводку с помощью `width`, `fill`, `opacity`, `cap` и `join`.

## Иконки

Используйте `Icon` для отображения масштабируемой векторной графики из встроенных каталогов иконок Ebi с окрашиванием через `fill` или [утилиты градиентов](../graphics.md#linear-gradients):

```ebi-demo-open
mut folder_size = 56pt

let folder = <Icon
    name="document-open-symbolic"
    set="adw"
    width={folder_size}
    fill="blue2"
    position={[-135pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>
let mail = <Icon
    name="mail"
    set="fluent"
    variant="filled"
    w-56
    fill="light1"
    position={[0pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>
let star = <Icon
    name="star"
    set="material"
    variant="rounded"
    w-60
    bg-linear-to-br
    from-yellow1
    to-orange3
    position={[135pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>

folder
mail
star

<Animation>
    <Animation flow="sequence">
        <Animation>
            {folder.shift([0pt, -28pt], duration = 700ms, ease = "smootherstep")}
            {folder.rotate_to(-14deg, duration = 700ms, ease = "smootherstep")}
            {animate(folder_size, to = 84pt, duration = 700ms, ease = "smootherstep")}
        </Animation>
        {wait(200ms)}
        <Animation>
            {folder.shift([0pt, 28pt], duration = 700ms, ease = "smootherstep")}
            {folder.rotate_to(0deg, duration = 700ms, ease = "smootherstep")}
            {animate(folder_size, to = 56pt, duration = 700ms, ease = "smootherstep")}
        </Animation>
    </Animation>
    <Animation flow="sequence" padding_start={250ms}>
        <Animation>
            {mail.shift([0pt, 24pt], duration = 450ms, ease = "smootherstep")}
            {mail.scale_to(0.85, duration = 450ms, ease = "smootherstep")}
        </Animation>
        <Animation>
            {mail.shift([0pt, -48pt], duration = 650ms, ease = "spring")}
            {mail.scale_to(1.32, duration = 650ms, ease = "spring")}
            {mail.fill_to(Color("green2"), duration = 650ms)}
        </Animation>
        <Animation>
            {mail.shift([0pt, 24pt], duration = 550ms, ease = "smootherstep")}
            {mail.scale_to(1, duration = 550ms, ease = "smootherstep")}
            {mail.fill_to(Color("light1"), duration = 550ms)}
        </Animation>
    </Animation>
    <Animation padding_start={450ms}>
        <Animation flow="sequence">
            <Animation>
                {star.shift([0pt, -26pt], duration = 750ms, ease = "smootherstep")}
                {star.scale_to(1.4, duration = 750ms, ease = "smootherstep")}
            </Animation>
            <Animation>
                {star.shift([0pt, 26pt], duration = 750ms, ease = "smootherstep")}
                {star.scale_to(1, duration = 750ms, ease = "smootherstep")}
            </Animation>
        </Animation>
        {star.rotate_to(360deg, duration = 1.5s, ease = "smootherstep")}
    </Animation>
</Animation>
```

| `set` | Каталог | `variant` |
| --- | --- | --- |
| `"adw"` (по умолчанию) | Adwaita и GNOME Icon Development Kit | `"symbolic"` (необязательный суффикс `-symbolic` в `name`) |
| `"fluent"` | Microsoft Fluent UI System Icons | `"regular"` (по умолчанию), `"filled"`, `"light"` |
| `"material"` | Google Material Symbols | `"outlined"` (по умолчанию), `"rounded"`, `"sharp"`, `"outlined-filled"`, `"rounded-filled"`, `"sharp-filled"` |

Задайте один размер (`width` или `height`) для пропорционального масштабирования или оба размера, чтобы центрировать иконку внутри области с сохранением пропорций. Также можно вызвать `Icon("search", set="material", width=24pt, fill=Color("blue2"))`.
