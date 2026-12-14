# Код

```ebi-demo-open
type PreviewEdit = "type" | "morph"
let effect: PreviewEdit = "type"
let pattern = r"0[0-9]"
let replacement = "04"
mut row = 1
mut column = 1
mut cursor_shape: "block" | "bar" = "block"
sig cursors: List<TextCursor> = [TextCursor(row, column, shape=cursor_shape)]
fn highlight(radius: Length): CodeTheme {
    return CodeTheme(selection=Color("#3584e470"), inactive_opacity=0.65, selection_radius=radius)
}

let view = <Code lang="python" width={84%} h-134 font_size={13pt} line_height={18pt}
    theme={highlight(0pt)} cursors={cursors} line_numbers={true} scope_indicators={true}
    position={[0pt, -14pt]} x_align={Align.Center} y_align={Align.Center}>
    def summarize(items):
        total = sum(items)
        return f"{total:02}"

    def report(items):
        label = summarize(items)
        return f"Total: {label}"
</Code>
let command_hint = <Text font={Font(["monospace"])} font_size={14pt} fill="blue2"
    position={[0pt, 81pt]} x_align={Align.Center} y_align={Align.Center}>NORMAL</Text>
view
command_hint
wait(450ms)
command_hint.edit("3Gf0v")
row = 3
column = 21
view.range(regex="0", within=view.range(name="summarize")).select(duration=250ms, ease="smooth")
wait(350ms)
command_hint.edit("l")
column = 22
view.range(regex=pattern).select(duration=250ms, ease="smooth")
view.style(theme=highlight(2pt), duration=500ms, ease="smooth")
wait(400ms)
command_hint.edit("<Esc>")
view.select(duration=200ms)
command_hint.edit(":%s/" + pattern + "/" + replacement + "/")
view.range(regex=pattern).select(duration=250ms, ease="smooth")
wait(650ms)
cursor_shape = "bar"
view.range(regex=pattern).edit(code=replacement, duration=750ms, animation=effect)
wait(400ms)
cursor_shape = "block"
command_hint.edit("ggzc")
row = 1
column = 1
view.range(name="summarize").fold(duration=150ms, ease="smooth")
wait(650ms)
command_hint.edit("zo")
view.range(name="summarize").unfold(duration=150ms, ease="smooth")
wait(900ms)
```

Предпросмотр воспроизводит последовательность редактирования в Vim. `v` запускает посимвольное выделение, `l` расширяет его, `:%s` заменяет совпадение с регулярным выражением, а `zc` и `zo` закрывают и открывают свёрнутый блок `summarize`. Измените `replacement` или попробуйте `effect = "morph"` в исходном коде.

Укажите для встроенного исходного кода атрибут `lang` и передайте его через `code={source}` или как буквальное тело XML-тега. Используйте `src="file.py"`, чтобы загрузить файл относительно исходного файла сцены. Фиксированные размеры позволяют [прокручивать содержимое](elements/box.md#scrolling) или [переносить длинные строки](elements/text.md).

По умолчанию `Code` использует моноширинный шрифт. `Text` по умолчанию использует шрифт без засечек.

Оба элемента принимают список курсоров. Нумерация строк и столбцов начинается с 1. Курсор `"bar"` обозначает точку вставки. Курсор `"block"` по умолчанию накрывает следующий символ. Чтобы настроить любой из них, задайте `color`, `width` или `radius`.

```ebi
<Text cursors={[
    TextCursor(1, 1, shape="block", color=Color("#62a0ea66")),
    TextCursor(1, 6, width=2pt, radius=1pt),
]}>Ready</Text>
```

## Патчи и редактирование

`CodeStyle`, `CodeTheme` и `CodeSpan` — названия записей, возвращаемых одноимёнными конструкторами. Для `Text.edit` и `Code.edit` длительность по умолчанию составляет `0s`. Для сворачивания и разворачивания по умолчанию используется `100ms`. Для остальных методов с длительностью по умолчанию установлено `300ms`. Задайте `ease`, чтобы изменить темп анимированного редактирования. По умолчанию используется `"spring"`.

```ebi-signature
view.edit(text?: String, font?: Font, animation: EditAnimation = "morph"): Animation
code.patch(patch?: String, src?: String, animation: EditAnimation = "morph",
           file?: String, range?: CodeRange): Animation
selection.edit(code?: String, src?: String, animation: EditAnimation = "morph",
               file?: String): Animation
```

Вызовите `edit(text, font=...)` на `Text` или `Code`, чтобы заменить его содержимое на таймлайне. Используйте `edit(font=...)`, чтобы изменить шрифт и сохранить текущий текст. Для текста, управляемого сигналом, привяжите шрифт к сигналу, чтобы менять его во времени. Элемент `Code` подсвечивает замену с учётом текущего языка. Используйте `selection.edit(code=...)` для замены диапазона исходного кода или передайте строку в формате unified diff в `code.patch(patch=...)`. Оба метода принимают файл с заменой или патчем через `src=...` вместо встроенного содержимого. Укажите `file`, если diff содержит изменения для нескольких файлов.

* `type` сохраняет общий префикс изменённого фрагмента, стирает текст до первого отличия, а затем печатает замену.
* `morph` перемещает сохраняющийся текст и плавно проявляет или скрывает появляющиеся и исчезающие символы.

`EditAnimation` имеет тип `"type" | "morph"`. Методы с длительностью принимают `Easing`, например `"linear"` или `"smooth"`.

## Выбор диапазона

```ebi-signature
code.range(name?: String, level?: Number, line?: Number, end_line?: Number,
           column?: Number, character?: Number, length?: Number,
           regex?: String, occurrence?: Number, within?: CodeRange): CodeRange
code.ranges(name?: String, level?: Number, line?: Number, end_line?: Number,
            column?: Number, character?: Number, length?: Number,
            regex?: String, within?: CodeRange): List<CodeRange>
```

`range` требует селектор и ровно одно совпадение. `ranges` возвращает все совпадения (возможно, пустой список); параметр `occurrence` доступен только в `range`.

| Селектор | Значение |
| --- | --- |
| `name="WorkQueue.push"` | Квалифицированное имя объявления; уникальное короткое имя также подходит. |
| `level=2` | Глубина синтаксической вложенности. |
| `line=24, end_line=28` | Интервал строк исходного кода. |
| `line=24, column=8, length=5` | Текст внутри строки исходного кода. |
| `character=120, length=8` | Текст по глобальному смещению в символах. |
| `regex="return [0-9]+", occurrence=2` | Совпадение с регулярным выражением; используйте сырые строки для фигурных скобок в регулярных выражениях. |
| `within=code.range(name="WorkQueue")` | Ограничить другой селектор этим интервалом. |

Нумерация строк, столбцов, символов и вхождений начинается с 1. Селектор `end_line` включает указанную строку; правая граница возвращаемых `CodeRange` не включена. Привязанные диапазоны относятся к конкретному представлению или ревизии. После применения патча выполняйте запрос заново; встроенные цепочки вызовов вычисляются в момент размещения их анимации.

## Сворачивание и стилизация

```ebi-demo-open
let alternate: "fade" | "morph" = "fade"
let view = <Code lang="python" width={86%} h-114 font_size={12pt}
    line_numbers={true} scope_indicators={true}
    x_align={Align.Center} y_align={Align.Center}>
    def total(x, y):
        result = x + y
        return result

    print(total(2, 3))
</Code>
let scope = view.range(name="total")
view
wait(500ms)
scope.fold(duration=300ms, ease="linear")
wait(400ms)
scope.unfold(duration=300ms, ease="linear")
wait(500ms)
scope.fold(animation=alternate, duration=300ms, ease="linear")
wait(400ms)
scope.unfold(animation=alternate, duration=300ms, ease="linear")
wait(500ms)
```

Первые сворачивание и разворачивание по умолчанию используют `"collapse"` и `"expand"`. Видимая высота тела блока меняется по мере смещения строк ниже. Вторая пара использует `"fade"` для перекрёстного затухания раскладок. Попробуйте `alternate = "morph"`, чтобы перемещать сохраняющийся текст и плавно скрывать и проявлять изменённые фрагменты.

```ebi-signature
selection.fold(animation: "collapse" | "morph" | "fade" = "collapse"): Animation
selection.unfold(animation: "expand" | "morph" | "fade" = "expand"): Animation
selection.select(): Animation
selection.scroll_to(align: "nearest" | "start" | "center" | "end" = "nearest"): Animation
selection.style(style: CodeStyle): Animation
code.select(ranges?: List<CodeRange>): Animation
code.style(spans?: List<CodeSpan>, theme?: CodeTheme,
           line_numbers?: Bool, scope_indicators?: Bool): Animation
```

Сворачивание затрагивает одну область видимости независимо от остальных. Выделение по строке или регулярному выражению выбирает самую внутреннюю содержащую его область видимости. Те же параметры анимации работают с `code.fold(range=selection)` и `code.unfold(range=selection)`.

`CodeStyle` принимает заливку, фон, непрозрачность, полужирное начертание, курсив, подчёркивание и зачёркивание; `CodeTheme` применяет правила для именованных захватов, а `CodeSpan` переопределяет стиль для явно указанных диапазонов исходного кода. Более поздние диапазоны имеют приоритет. `code.select()` сбрасывает выделение; `code.style(spans=[])` очищает переопределения диапазонов.

Задайте `selection` в `CodeTheme`, чтобы управлять цветом и прозрачностью выделения, и `selection_radius` — для радиуса скругления его углов. Используйте `code.style(theme=..., duration=...)`, чтобы анимировать любое из этих изменений, пока диапазон выделен. Задайте `inactive_opacity=1`, чтобы окружающий код сохранял полную непрозрачность.

Номера строк и индикаторы областей видимости по умолчанию скрыты. Анимируйте их с помощью `code.style(line_numbers=true, scope_indicators=true)`. Шевроны областей видимости поворачиваются при сворачивании. Свойство, управляемое сигналом, должно изменяться через его вход, а не через второй источник стиля или патча.

Встроенные языки: Ebi, Python, Rust, JavaScript, TypeScript, TSX, C/C++, JSON, Bash, TOML, YAML, SQL и обычный текст. Некорректный отображаемый код остаётся видимым и сопровождается синтаксической диагностикой.
