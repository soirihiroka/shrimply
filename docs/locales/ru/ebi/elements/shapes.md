# Фигуры и иконки

## Векторные контуры

Используйте `Path` для рисования ломаных линий, дуг окружности и замкнутых векторных фигур. Каждый сегмент начинается там, где закончился предыдущий: `{to = [x, y]}` рисует прямую линию, а `{center = [cx, cy], sweep = angle}` проводит дугу вокруг `center` (положительные углы направлены по часовой стрелке; `360deg` рисует полную окружность).

```ebi-demo-open
mut head = 0.25

Path(start=[-110pt, -24pt], segments=[
    {to=[-58pt, -24pt]},
    {center=[-58pt, 0pt], sweep=90deg},
    {to=[-34pt, 32pt]},
], width=6pt, cap="round", fill=Color("blue2"))

Path(position=[18pt, 0pt], start=[26pt, 0pt],
    segments=[{center=[0pt, 0pt], sweep=360deg}],
    closed=true, fill=Color("purple3"))

Path(position=[102pt, 0pt], start=[28pt, 0pt],
    segments=[{center=[0pt, 0pt], sweep=360deg}],
    closed=true, width=5pt, cap="round", progress=head, span=0.35, fill=Color("orange3"))

animate(head, to=1, duration=1.8s, ease="linear")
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
<Box w-240 h-100 rounded-xl bg-dark4 flex-row items-center justify-center gap-20
    x_align={Align.Center} y_align={Align.Center}>
    <Icon name="document-open-symbolic" set="adw" w-40 fill="blue2"/>
    <Icon name="mail" set="fluent" variant="filled" w-40 fill="light1"/>
    <Icon name="star" set="material" variant="rounded" w-52 h-40
        bg-linear-to-br from-yellow1 to-orange3/>
</Box>
```

| `set` | Каталог | `variant` |
| --- | --- | --- |
| `"adw"` (по умолчанию) | Adwaita и GNOME Icon Development Kit | `"symbolic"` (необязательный суффикс `-symbolic` в `name`) |
| `"fluent"` | Microsoft Fluent UI System Icons | `"regular"` (по умолчанию), `"filled"`, `"light"` |
| `"material"` | Google Material Symbols | `"outlined"` (по умолчанию), `"rounded"`, `"sharp"`, `"outlined-filled"`, `"rounded-filled"`, `"sharp-filled"` |

Задайте один размер (`width` или `height`) для пропорционального масштабирования или оба размера, чтобы центрировать иконку внутри области с сохранением пропорций. Также можно вызвать `Icon("search", set="material", width=24pt, fill=Color("blue2"))`.
