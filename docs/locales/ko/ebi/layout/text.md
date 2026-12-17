# 텍스트

`Text`는 [Box 레이아웃](../layout.md)에 참여하며 애니메이션 콘텐츠 편집, 글꼴 교체 및 표시되는 커서를 지원하는 스타일이 적용된 여러 줄 타이포그래피를 렌더링합니다.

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


## 줄 바꿈 및 공백

`Text`는 기본적으로 `whitespace-normal`을 사용합니다(반면 [코드](../code.md)는 기본적으로 `whitespace-pre` 사용). `Text`에 유틸리티를 직접 적용하거나 감싸는 `Box`에서 상속받거나, `white_space={mode}`를 바인딩해 동적으로 전환할 수 있습니다.

| 유틸리티 | 공백 및 탭 | 명시적 줄 바꿈 | 박스 가장자리에서 줄 바꿈 |
| --- | --- | --- | --- |
| `whitespace-normal` | 축소 | 축소 | 예 |
| `whitespace-pre-wrap` | 유지 | 유지 | 예 |
| `whitespace-pre-line` | 축소 | 유지 | 예 |
| `whitespace-nowrap` | 축소 | 축소 | 아니오 |
| `whitespace-pre` | 유지 | 유지 | 아니오 |

고정 너비를 초과하는 긴 토큰을 끊으려면 `wrap-anywhere` 또는 `wrap-break-word`(`overflow_wrap`)를 추가하고, 가로 넘침을 잘라내려면 `overflow-x-hidden`을 추가하세요.

## 글꼴 및 굵기

- `Font(["Bricolage Grotesque", "sans-serif"])`는 설치된 글꼴, 내장 글꼴, 원격 Google Fonts 또는 상대 글꼴 파일 경로로 이루어진 순서 있는 대체(fallback) 스택을 지정합니다. `Text`의 기본값은 `Font(["sans-serif"])`이고, [코드](../code.md)의 기본값은 `Font(["monospace"])`입니다.
- `font_size={24pt}`(또는 `text-sm`, `text-base`, `text-lg`, `text-xl`, `title`)와 `font_weight={650}`(`1`~`1000`, 기본값 `400`; 가변 글꼴은 중간 굵기를 부드럽게 보간)을 설정하세요.
- `fill="light1"`, `text-blue2` 또는 [선형 그라데이션](../graphics.md#linear-gradients)을 설정하세요.

## 텍스트 편집 및 커서

타임라인에서 `Text` 요소의 문자열이나 `Font`를 교체하려면 `.edit(...)`을 사용하고, 1부터 시작하는 `(row, column)` 커서를 하나 이상 표시하려면 `TextCursor` 값을 연결하세요.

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

- `"type"`은 공통 접두사를 유지하고 첫 번째 차이점까지 백스페이스로 지운 뒤 새 문자를 입력합니다.
- `"morph"`는 유지되는 문자를 새 위치로 이동시키면서 추가되거나 제거된 문자를 페이드 처리합니다.
- `text` 없이 `line.edit(font=new_font)`을 호출하면 제자리에서 글꼴만 교체합니다(텍스트 자체가 시그널로 구동되는 경우 `font={sig_font}`를 바인딩하세요).
- `Text` 또는 [코드](../code.md)에 `cursors=[TextCursor(1, 1, shape="block", color=Color("#62a0ea66"))]`를 전달하세요(`"bar"`는 삽입 지점을 표시하고 `"block"`은 문자 셀을 덮습니다).
