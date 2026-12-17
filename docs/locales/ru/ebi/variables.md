# Переменные

```ebi-demo-open
mut level = 0.25
let track_width = 252pt
sig bar_width = track_width * level
sig diameter = 32pt + 88pt * level
sig angle = 180deg * level

<Box flex-col items-center gap-12 x_align={Align.Center} y_align={Align.Center}>
    <Box width={track_width} h-120>
        <Box absolute width={diameter} height={diameter} rounded-full bg-green3
            position={[-25%, 0%]} x_align={Align.Center} y_align={Align.Center} />
        <Box absolute w-84 h-54 rounded-6 bg-orange2 rotation={angle}
            position={[25%, 0%]} x_align={Align.Center} y_align={Align.Center} />
    </Box>
    <Text font_size={36pt} font_weight={650} fill="light1">{level:.0%}</Text>
    <Box width={track_width} h-8 rounded-full bg-dark3>
        <Box absolute width={bar_width} h-full rounded-full bg-blue3
            x_align={Align.Start} y_align={Align.Center} />
    </Box>
</Box>

animate(level, to=0.9, duration=1.4s, ease="smootherstep")
animate(level, to=0.25, duration=1.4s, ease="smootherstep")
```


## Связывания и реактивность

В Ebi есть три формы связывания:

- `let` захватывает неизменяемый снимок значения в его текущем состоянии.
- `mut` создаёт изменяемый вход, который можно переназначить или анимировать с помощью `animate(...)`.
- `sig` определяет реактивный сигнал, вычисляемый из других входов и автоматически обновляющийся при изменении любого из них.

Стандартные имена защищены, а затенение внешнего связывания является ошибкой.

Атрибуты элементов сохраняют живые выражения. Используйте `let saved = level`, когда нужен снимок значения вместо живой зависимости. Выражения сигналов должны быть чистыми, а две анимации не могут одновременно записывать в один и тот же вход `mut`.

О передаче и возврате живых сигналов в функциях читайте в разделе [«Параметры и возвращаемые значения сигналов»](functions.md#signal-parameters-and-returns). Об анимации сигналов по ключевым кадрам читайте в разделе [«Кривые»](types/curves.md).

## Отражённые входы

`reflect(default, key=..., label=...)` открывает типизированный вход времени выполнения на уровне модуля, позволяя изменять значения в инспекторе Shrimply, браузерной песочнице или через [CLI](cli.md#reflected-input-overrides):

```ebi-demo
let title = reflect("Opening titles")
let accent = reflect(Color("blue3"), key="palette.accent", label="Accent Color")
let max_lines: Option<Number> = reflect(None)
let opacity: Percent<0%, 100%, 5%> = reflect(50%)
let style = { fill=reflect(Color("light1")), radius=reflect(12pt) }
{title=title, colors=[accent, style.fill], max_lines=max_lines, opacity=opacity, style=style}
```


### Ограниченные числовые типы и типы с единицами измерения

`Percent<0%, 100%, 5%>` объявляет включительный минимум, включительный максимум и шаг элемента управления в инспекторе именно в этом порядке. Все три аргумента используют единицы измерения базового типа — например, `Number<0.25, 3, 0.05>` для скорости воспроизведения или `Duration<0s, 2s, 50ms>` для задержки. Явное значение вроде `53%` всё равно допустимо внутри границ, причём Ebi проверяет границы как для значений по умолчанию, так и для переопределений.

Укажите имя любого из аргументов, чтобы задать их независимо. Например, `Length<step=1pt>` оставляет длину неограниченной и задаёт шаг элемента управления в инспекторе 1 pt. `Length<12pt, step=1pt>` также устанавливает минимум. Пропущенные границы и шаги используют настройки базового типа.

### Правила отражения

- Ключи по умолчанию имеют вид `relative/file.ebi::variable_name` (плюс пути к вложенным полям, например `style.fill`). Задайте явный `key="..."`, чтобы сохранённые переопределения сохранялись при переименовании переменных; дублирующиеся ключи вызывают ошибку.
- `reflect` должен выполняться один раз в области видимости модуля, вне вспомогательных функций, циклов и веток. В объявлении `sig` он должен быть всем инициализатором целиком; вычисления выносите в отдельный сигнал.

### Обмен значениями между клипами

В Shrimply запись `let gain = reflect(100)` даёт клипу редактируемую константу. Используйте `sig level = reflect(0.25)`, если вход также должен принимать подключение. Значение по умолчанию используется локально, пока вы его не переопределите или не подключите источник.

Добавьте `export` перед `let` или `sig` верхнего уровня, чтобы сделать значение доступным другим клипам. Например, эта сцена экспортирует изменяющееся число и редактируемый цвет.

```ebi
export let accent = reflect(Color("red"))
mut progress = 0
export sig wave = progress * 0.5
<Box w-100 h-100 fill={accent} opacity={wave}/>
animate(progress, to=1, duration=2s)
```

В инспекторе **Signals** принимающего клипа выберите совместимый экспорт в меню **source** для нужного входа. В списке отображаются сцены и [выражения свойств](expressions.md) из той же последовательности, а подключения, создающие цикл, исключаются. Shrimply считывает источник в текущий момент последовательности по собственным часам исходного клипа. Выберите **Local**, чтобы отключить источник и вернуть локальное значение. Отсутствующий экспорт отображается как **Unavailable**, пока вы не отключите его или не выберете замену.
