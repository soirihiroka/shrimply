# Фигуры и иконки

Используйте `Path` для рисования линий, дуг, окружностей и замкнутых фигур. Каждый сегмент начинается в конечной точке предыдущего. Линия задаёт свою конечную точку через `to`. Дуга задаёт центр (`center`) и угол охвата (`sweep`). Расстояние от текущей точки до центра определяет радиус. Положительные углы идут по часовой стрелке, отрицательные — против часовой стрелки, а 360 градусов образуют полную окружность.

```ebi-demo-open
Path(start = [-52pt, -24pt], segments = [
    {to = [0pt, -24pt]},
    {center = [0pt, 0pt], sweep = 90deg},
    {to = [24pt, 32pt]},
], width = 6pt, cap = "round", fill = Color("blue2"))

Path(position = [95pt, 0pt], start = [24pt, 0pt],
    segments = [{center = [0pt, 0pt], sweep = 360deg}],
    closed = true, fill = Color("purple3"))
```

По умолчанию незамкнутый путь использует обводку толщиной 1pt. Задайте `width`, чтобы изменить её. Замкнутый путь соединяет первую и последнюю точки и заливает ограниченную область, если не задана толщина обводки. `cap` принимает `"butt"` (по умолчанию), `"round"` или `"square"`. `join` принимает `"round"` (по умолчанию), `"bevel"` или `"miter"`.

Используйте [цвета и градиенты](../types/colors.md) для заливки и [методы анимации](../animation.md#animation-methods) для перемещения или постепенного отображения путей. Для прямоугольных элементов, которым также нужна компоновка или скруглённые углы, используйте `Box`.

## Иконки

Используйте `Icon` для отрисовки иконок из встроенного набора. Используйте `fill` или утилиты градиентов для раскрашивания графики, включая её штрихи. Иконки представляют собой векторные контуры и масштабируются вместе со сценой.

```ebi-demo-open
<Box w-240 h-100 rounded-xl bg-dark4 flex-row items-center justify-center gap-20
    x_align={Align.Center} y_align={Align.Center}>
    <Icon name="document-open-symbolic" set="adw" w-40 fill="blue2"/>
    <Icon name="mail" set="fluent" variant="filled" w-40 fill="light1"/>
    <Icon name="star" set="material" variant="rounded" w-52 h-40
        bg-linear-to-br from-yellow1 to-orange3/>
</Box>
```

| `set` | Графика | `variant` |
| --- | --- | --- |
| `adw` (по умолчанию) | Adwaita и GNOME Icon Development Kit | `symbolic` |
| `fluent` | Microsoft Fluent UI System Icons | `regular` (по умолчанию), `filled`, `light` |
| `material` | Google Material Symbols | `outlined` (по умолчанию), `rounded`, `sharp`, `outlined-filled`, `rounded-filled`, `sharp-filled` |

Имена Adwaita допускают необязательный суффикс `-symbolic`. В Fluent и Material используются такие имена, как `mail`, `arrow_left` и `calendar_month`. Доступность зависит от конкретной иконки и варианта. API поддерживает графику на основе векторных контуров и сообщает об ошибке для иконок, требующих встроенных растровых изображений или SVG-эффектов.

По умолчанию иконка имеет свой исходный размер. Задайте `width` или `height`, чтобы изменить её размер пропорционально. Если заданы оба параметра, графика центрируется внутри рамки с сохранением соотношения сторон. Иконки поддерживают обычные свойства компоновки и анимации элементов, включая непрозрачность, поворот и масштаб. Также можно вызвать `Icon("search", set = "material", width = 24pt, fill = Color("blue2"))`.
