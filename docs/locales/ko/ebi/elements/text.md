# 텍스트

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

줄 바꿈 규칙이 바뀔 때마다 패널이 좁아졌다 넓어졌다 합니다. *First* 뒤의 공백, *Second* 앞의 줄 바꿈, 그리고 긴 단어가 나뉘는 위치를 살펴보세요.

삼중 따옴표는 줄 바꿈과 공백을 그대로 유지합니다. 문자열 양끝의 공백을 제거하려면 `.trim()`을 호출하세요. 중괄호를 리터럴 텍스트로 취급하려면 `r"""`를 사용하세요.

## 줄 바꿈 규칙 선택

`Text`는 기본적으로 `whitespace-normal`을 사용합니다. 텍스트나 상위 `Box`에 유틸리티를 적용하거나, 애니메이션 중에 규칙을 변경하려면 `white_space={mode}`를 바인딩하세요.

| 유틸리티 | 공백 및 탭 | 명시적 줄 바꿈 | 상자 가장자리에서 줄 바꿈 |
| --- | --- | --- | --- |
| `whitespace-normal` | 축소 | 축소 | 예 |
| `whitespace-pre-wrap` | 유지 | 유지 | 예 |
| `whitespace-pre-line` | 축소 | 유지 | 예 |
| `whitespace-nowrap` | 축소 | 축소 | 아니오 |
| `whitespace-pre` | 유지 | 유지 | 아니오 |

고정 너비를 넘치는 긴 단어를 끊으려면 `wrap-anywhere` 또는 `wrap-break-word`를 사용하세요. 넘치는 영역을 잘라내려면 `overflow-x-hidden`을 사용하세요. [Code](../code.md)는 기본적으로 `whitespace-pre`를 사용하며 줄이 바뀔 때도 원본 줄 번호를 유지합니다.

## 글꼴 선택

글꼴 패밀리와 크기를 선택하려면 `font_size={24pt}`와 `font={Font(["sans-serif"])}`를 설정하세요.

더 굵은 텍스트를 원하면 `font_weight={650}`을 설정하세요. 굵기 범위는 1부터 1000까지이며 기본값은 400입니다. 가변 글꼴은 지정된 스타일 사이의 굵기 값도 사용할 수 있습니다.
