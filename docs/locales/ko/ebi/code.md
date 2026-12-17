# 코드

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


인라인 코드는 리터럴 XML 본문이나 `lang="..."`와 함께 `code={source}`로 전달하거나, `src="file.py"`로 장면 기준 상대 경로 파일을 불러오세요. 고정 크기를 지정하면 [스크롤](layout.md#overflow-and-scrolling)하거나 [긴 줄을 줄 바꿈](layout/text.md#wrapping-and-whitespace)할 수 있으며, `TextCursor` 옵션은 [텍스트와 글꼴](layout/text.md#text-editing-and-cursors)을 참고하세요.

내장 언어: Ebi, Python, Rust, JavaScript, TypeScript, TSX, C/C++, JSON, Bash, TOML, YAML, SQL 및 일반 텍스트.

## 패치 및 편집

```ebi-signature
code.edit(text?: String, font?: Font, animation: "morph" | "type" = "morph"): Animation
code.patch(patch?: String, src?: String, animation: "morph" | "type" = "morph",
           file?: String, range?: CodeRange): Animation
selection.edit(code?: String, src?: String, animation: "morph" | "type" = "morph",
               file?: String): Animation
```

- 전체 블록(`code.edit`)이나 선택한 범위(`selection.edit`)를 교체하거나, 통합 diff를 적용합니다(`code.patch`, 디스크에서 읽으려면 `src="..."`, 다중 파일 diff에는 `file="..."` 전달).
- `"type"`은 첫 번째 차이점까지 백스페이스로 지운 뒤 교체 텍스트를 입력하고, `"morph"`는 유지되는 토큰을 이동시키며 추가되거나 제거된 텍스트를 크로스페이드합니다.
- `edit`의 기본 지속 시간은 `0s`이고, `patch`의 기본값은 `ease="spring"`과 함께 `300ms`입니다.

## 범위 선택

```ebi-signature
code.range(name?: String, level?: Number, line?: Number, end_line?: Number,
           column?: Number, character?: Number, length?: Number,
           regex?: String, occurrence?: Number, within?: CodeRange): CodeRange
code.ranges(name?: String, level?: Number, line?: Number, end_line?: Number,
            column?: Number, character?: Number, length?: Number,
            regex?: String, within?: CodeRange): List<CodeRange>
```

`range`는 고유한 일치가 필요하며(`occurrence`로 모호성을 해소), `ranges`는 모든 일치를 반환합니다. 줄, 열, 문자 및 출현 횟수는 1부터 시작합니다(`end_line` 포함). `patch` 적용 후에는 범위를 다시 조회하세요.

| 선택자 | 일치 대상 |
| --- | --- |
| `name="WorkQueue.push"` | 정규화된 이름 또는 고유한 단순 이름으로 선언 일치. |
| `level=2` | 구문 트리 깊이. |
| `line=24, end_line=28` | 양 끝을 포함하는 줄 구간. |
| `line=24, column=8, length=5` | 한 줄 내의 구간. |
| `character=120, length=8` | 전역 문자 오프셋과 길이. |
| `regex=r"return [0-9]+", occurrence=2` | 정규식 일치 항목. |
| `within=code.range(name="WorkQueue")` | 다른 선택자를 바깥쪽 범위로 제한. |

## 접기 및 스타일 지정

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

- `fold`와 `unfold`의 기본 지속 시간은 `100ms`입니다(`selection`을 포함하는 가장 안쪽 범위를 대상으로 함).
- `CodeStyle`은 `fill`, `background`, `opacity`, `bold`, `italic`, `underline`, `strike`를 설정하고, `CodeTheme`은 캡처 규칙, `selection` 색상, `selection_radius`, `inactive_opacity`를 구성하며, `CodeSpan`은 명시적 범위를 덮어씁니다.
- `code.select()`는 강조 표시를 지우고, `code.style(spans=[])`는 스팬 덮어쓰기를 지웁니다.
