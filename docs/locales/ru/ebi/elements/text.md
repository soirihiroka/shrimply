# Текст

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

Панель поочерёдно сужается и расширяется по мере изменения правил переноса. Обратите внимание на пробелы после *First*, перенос строки перед *Second* и на то, в каком месте разрывается длинное слово.

Тройные кавычки сохраняют переносы строк и пробелы. Вызовите `.trim()`, чтобы удалить пробельные символы по краям строки. Используйте `r"""`, если хотите, чтобы фигурные скобки обрабатывались как обычный текст.

## Выберите правило переноса

По умолчанию `Text` использует `whitespace-normal`. Примените утилиту к тексту или его родительскому `Box`, либо привяжите `white_space={mode}`, чтобы менять правило во время анимации.

| Утилита | Пробелы и табуляция | Явные переносы строк | Перенос по краю блока |
| --- | --- | --- | --- |
| `whitespace-normal` | Схлопывать | Схлопывать | Да |
| `whitespace-pre-wrap` | Сохранять | Сохранять | Да |
| `whitespace-pre-line` | Схлопывать | Сохранять | Да |
| `whitespace-nowrap` | Схлопывать | Схлопывать | Нет |
| `whitespace-pre` | Сохранять | Сохранять | Нет |

Используйте `wrap-anywhere` или `wrap-break-word`, чтобы переносить длинное слово, которое выходит за пределы фиксированной ширины. Чтобы обрезать переполнение, используйте `overflow-x-hidden`. Элемент [Code](../code.md) по умолчанию использует `whitespace-pre` и сохраняет номера исходных строк при переносе строки.

## Выберите шрифт

Задайте `font_size={24pt}` и `font={Font(["sans-serif"])}`, чтобы выбрать семейство и размер шрифта.

Задайте `font_weight={650}` для более жирного текста. Насыщенность принимает значения от 1 до 1000 и по умолчанию равна 400. Вариативные шрифты могут использовать значения насыщенности между своими именованными начертаниями.
