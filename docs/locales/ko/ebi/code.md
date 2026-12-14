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

미리보기는 Vim 편집 시퀀스를 따릅니다. `v`는 문자 단위 선택을 시작하고, `l`은 선택을
확장하며, `:%s`는 정규식 일치 항목을 바꾸고, `zc`와 `zo`는 `summarize` 폴드를 닫고
엽니다. 소스에서 `replacement`를 변경하거나 `effect = "morph"`를 시도해 보세요.

인라인 소스에는 `lang`을 지정하고 `code={source}` 또는 리터럴 XML 본문으로 전달하세요.
씬 소스를 기준으로 상대 경로의 파일을 불러오려면 `src="file.py"`를 사용하세요.
고정 크기를 설정하면 [스크롤](elements/box.md#scrolling)하거나 [긴 줄을 줄 바꿈](elements/text.md)할 수 있습니다.

`Code`의 기본 글꼴은 고정폭(monospace)이고, `Text`의 기본 글꼴은 산세리프(sans-serif)입니다.

둘 다 커서 목록을 받습니다. 줄과 열 번호는 1부터 시작합니다. `"bar"` 커서는
삽입 지점을 표시합니다. `"block"` 커서는 기본적으로 다음 문자를 덮습니다.
두 모양 중 하나를 사용자 지정하려면 `color`, `width` 또는 `radius`를 설정하세요.

```ebi
<Text cursors={[
    TextCursor(1, 1, shape="block", color=Color("#62a0ea66")),
    TextCursor(1, 6, width=2pt, radius=1pt),
]}>Ready</Text>
```

## 패치 및 편집

`CodeStyle`, `CodeTheme`, `CodeSpan`은 같은 이름의 생성자가 반환하는 레코드의
이름입니다. `Text.edit` 및 `Code.edit`의 기본 지속 시간은 `0s`입니다.
접기와 펼치기의 기본값은 `100ms`이며, 그 밖의 시간 기반 메서드의 기본값은 `300ms`입니다.
시간 기반 편집의 속도감을 바꾸려면 `ease`를 설정하세요. 기본값은 `"spring"`입니다.

```ebi-signature
view.edit(text?: String, font?: Font, animation: EditAnimation = "morph"): Animation
code.patch(patch?: String, src?: String, animation: EditAnimation = "morph",
           file?: String, range?: CodeRange): Animation
selection.edit(code?: String, src?: String, animation: EditAnimation = "morph",
               file?: String): Animation
```

`Text` 또는 `Code`에서 `edit(text, font=...)`를 사용하면 타임라인에서 내용을 바꿀 수
있습니다. 현재 텍스트를 유지한 채 글꼴만 바꾸려면 `edit(font=...)`를 사용하세요.
시그널로 구동되는 텍스트의 경우 시간에 따라 글꼴을 변경하려면 글꼴을 시그널에
바인딩하세요. `Code`는 교체된 내용을 현재 언어로 구문 강조합니다. 소스 범위를 바꾸려면
`selection.edit(code=...)`를 사용하고, unified diff 문자열을 전달하려면
`code.patch(patch=...)`를 사용하세요. 두 메서드 모두 인라인 내용 대신 `src=...`를 통해
교체 파일이나 패치 파일을 받을 수 있습니다. diff에 여러 파일의 변경 사항이 포함된 경우
`file`을 지정하세요.

* `type`은 변경된 구간의 공통 접두사를 유지하고, 첫 번째 차이가 나는 위치까지 백스페이스로 지운 다음, 새 텍스트를 타이핑합니다.
* `morph`는 유지되는 텍스트를 이동시키고, 새로 들어오거나 사라지는 문자를 페이드 처리합니다.

`EditAnimation`은 `"type" | "morph"`입니다. 시간 기반 메서드는 `"linear"`나 `"smooth"` 같은 `Easing`을 인자로 받습니다.

## 범위 선택

```ebi-signature
code.range(name?: String, level?: Number, line?: Number, end_line?: Number,
           column?: Number, character?: Number, length?: Number,
           regex?: String, occurrence?: Number, within?: CodeRange): CodeRange
code.ranges(name?: String, level?: Number, line?: Number, end_line?: Number,
            column?: Number, character?: Number, length?: Number,
            regex?: String, within?: CodeRange): List<CodeRange>
```

`range`에는 선택자와 고유한 일치 항목이 필요합니다. `ranges`는 모든 일치 항목을
반환하며(빈 결과일 수 있음), `occurrence`는 `range`에서만 사용할 수 있습니다.

| 선택자 | 의미 |
| --- | --- |
| `name="WorkQueue.push"` | 정규화된 선언 이름입니다. 고유한 단순 이름도 사용할 수 있습니다. |
| `level=2` | 구문 깊이입니다. |
| `line=24, end_line=28` | 소스 줄 구간입니다. |
| `line=24, column=8, length=5` | 소스 줄 내의 텍스트입니다. |
| `character=120, length=8` | 전체 문자 오프셋 위치의 텍스트입니다. |
| `regex="return [0-9]+", occurrence=2` | 정규식 일치 항목입니다. 정규식의 중괄호에는 raw 문자열을 사용하세요. |
| `within=code.range(name="WorkQueue")` | 다른 선택자의 검색 범위를 이 구간으로 제한합니다. |

줄, 열, 문자 오프셋 및 출현 횟수는 1부터 시작합니다. `end_line` 선택자는
해당 줄을 포함하지만, 반환된 `CodeRange`의 끝점은 배타적(exclusive)입니다.
바인딩된 범위는 하나의 뷰/리비전에 속합니다. 패치 후에는 다시 조회하세요. 인라인
체인은 애니메이션이 배치될 때 해석됩니다.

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

첫 번째 접기 및 펼치기는 기본적으로 `"collapse"`와 `"expand"`를 사용합니다.
아래쪽 줄들이 이동하면서 본문의 표시 높이가 변합니다. 두 번째 쌍은 레이아웃을
크로스페이드하기 위해 `"fade"`를 사용합니다. 유지되는 텍스트를 이동시키고 변경된
부분을 페이드 처리하려면 `alternate = "morph"`를 시도해 보세요.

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

접기는 하나의 스코프에 독립적으로 적용됩니다. 줄 또는 정규식 선택은 이를 감싸는
가장 안쪽 스코프를 선택합니다. `code.fold(range=selection)` 및
`code.unfold(range=selection)`에서도 동일한 애니메이션 옵션을 사용할 수 있습니다.

`CodeStyle`은 채우기, 배경, 불투명도, 굵게, 기울임꼴, 밑줄, 취소선을 지원합니다.
`CodeTheme`은 이름 지정 캡처 규칙을 적용하며, `CodeSpan`은 명시적 소스 범위를
재정의합니다. 나중에 지정된 스팬이 우선합니다. `code.select()`는 선택을 지우고,
`code.style(spans=[])`는 스팬 재정의를 지웁니다.

강조 색상과 알파값을 제어하려면 `CodeTheme`의 `selection`을 설정하고,
모서리 반경을 제어하려면 `selection_radius`를 설정하세요. 범위가 선택된 상태에서
이 변경 사항에 애니메이션을 적용하려면 `code.style(theme=..., duration=...)`를
사용하세요. 주변 코드의 불투명도를 최대로 유지하려면 `inactive_opacity=1`을 설정하세요.

줄 번호와 스코프 표시기는 기본적으로 숨겨져 있습니다.
`code.style(line_numbers=true, scope_indicators=true)`로 애니메이션과 함께 표시할 수
있습니다. 스코프 화살표(chevron)는 접기에 따라 회전합니다. 시그널이 소유한 속성은
별도의 style/patch 작성기 대신 해당 입력을 통해 변경해야 합니다.

내장 지원 언어: Ebi, Python, Rust, JavaScript, TypeScript, TSX, C/C++, JSON,
Bash, TOML, YAML, SQL 및 일반 텍스트(plain text). 구문 오류가 있는 코드도
구문 진단 정보와 함께 화면에 계속 표시됩니다.
