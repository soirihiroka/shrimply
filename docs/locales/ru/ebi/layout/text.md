# Текст

`Text` отображает стилизованную многострочную типографику, участвует в [компоновке Box](../layout.md) и поддерживает анимированное редактирование содержимого, смену шрифтов и видимые курсоры.

```ebi-demo-open
let sample = """
First   line.
Second line with several words.
AnExtraordinarilyLongWord
""".trim()

mut mode: "normal" | "pre-wrap" | "nowrap" | "pre-line" = "normal"
mut breaking: "normal" | "anywhere" = "normal"
mut panel_width = 300pt
let heading = <Text font_size={20pt} fill="blue2" position={[0pt,-90pt]}>{mode} · {breaking}</Text>
let panel = <Box width={panel_width} height={145pt} p-16 rounded-lg bg-card_bg_dark
    white_space={mode} overflow_wrap={breaking} overflow-x-hidden
    x_align={Align.Center} y_align={Align.Center}>
    <Text font_size={18pt} text={sample} />
</Box>
panel
heading

let resize = <Animation flow="sequence">
    {animate(panel_width, to=185pt, duration=1.4s, ease="smootherstep")}
    {animate(panel_width, to=300pt, duration=1.4s, ease="smootherstep")}
</Animation>

<Animation>
    {resize.repeat(3)}
    <Animation flow="sequence">
        {wait(800ms)}
        {animate(mode, to="pre-wrap", duration=0s)}
        {wait(1.6s)}
        {animate(breaking, to="anywhere", duration=0s)}
        {wait(1.2s)}
        {animate(mode, to="nowrap", duration=0s)}
        {wait(1.3s)}
        {animate(mode, to="pre-line", duration=0s)}
        {wait(1.5s)}
        {animate(mode, to="normal", duration=0s)}
        {animate(breaking, to="normal", duration=0s)}
    </Animation>
</Animation>
```


## Перенос и пробельные символы

По умолчанию `Text` использует `whitespace-normal` (тогда как [Код](../code.md) использует `whitespace-pre`). Примените утилиту непосредственно к `Text`, унаследуйте её от внешнего `Box` или привяжите `white_space={mode}` для динамического переключения:

| Утилита | Пробелы и табуляция | Явные переносы строк | Перенос по краю блока |
| --- | --- | --- | --- |
| `whitespace-normal` | Схлопывать | Схлопывать | Да |
| `whitespace-pre-wrap` | Сохранять | Сохранять | Да |
| `whitespace-pre-line` | Схлопывать | Сохранять | Да |
| `whitespace-nowrap` | Схлопывать | Схлопывать | Нет |
| `whitespace-pre` | Сохранять | Сохранять | Нет |

Добавьте `wrap-anywhere` или `wrap-break-word` (`overflow_wrap`), чтобы разбивать длинные токены, превышающие фиксированную ширину, и `overflow-x-hidden`, чтобы обрезать горизонтальное переполнение.

## Шрифты и начертания

- `Font(["Bricolage Grotesque", "sans-serif"])` задаёт упорядоченный список резервных шрифтов из установленных, встроенных или удалённых Google Fonts, либо относительный путь к файлу шрифта. `Text` по умолчанию использует `Font(["sans-serif"])`; [Код](../code.md) по умолчанию использует `Font(["monospace"])`.
- Задайте `font_size={24pt}` (или `text-sm`, `text-base`, `text-lg`, `text-xl`, `title`) и `font_weight={650}` (от `1` до `1000`, по умолчанию `400`; вариативные шрифты плавно интерполируют промежуточные насыщенности).
- Задайте `fill="light1"`, `text-blue2` или [линейный градиент](../graphics.md#linear-gradients).

## Редактирование текста и курсоры

Используйте `.edit(...)`, чтобы заменить строку или `Font` элемента `Text` на временной шкале, и передайте значения `TextCursor` для отображения одного или нескольких курсоров `(row, column)` с нумерацией от 1:

```ebi-demo-open
let line = <Text font_size={28pt} font_weight={650} fill="light1"
    x_align={Align.Center} y_align={Align.Center}>Draft cut</Text>
line
wait(450ms)
line.edit("Draft timeline", animation="type", duration=650ms)
wait(450ms)
line.edit("Final timeline", animation="morph", duration=650ms)
wait(500ms)
```

```ebi-signature
text.edit(
    text?: String,
    font?: Font,
    animation: "morph" | "type" = "morph",
    duration: Duration = 0s,
    ease: Easing = "spring"
): Animation

TextCursor(
    row: Number,
    column: Number,
    shape: "bar" | "block" = "bar",
    color?: Color,
    width?: Length,
    radius?: Length
): TextCursor
```

- `"type"` сохраняет общий префикс, стирает символы назад до первого отличия и набирает новые символы.
- `"morph"` перемещает оставшиеся символы на их новые позиции, плавно проявляя добавленные и скрывая удалённые символы.
- Вызовите `line.edit(font=new_font)` без `text`, чтобы заменить шрифт на месте (или привяжите `font={sig_font}`, если сам текст управляется сигналом).
- Передайте `cursors=[TextCursor(1, 1, shape="block", color=Color("#62a0ea66"))]` элементу `Text` или [Код](../code.md) (`"bar"` отмечает точку вставки; `"block"` покрывает ячейку символа).
