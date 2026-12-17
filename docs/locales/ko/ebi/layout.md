# 레이아웃

`Box`는 Ebi의 범용 레이아웃 컨테이너이자 둥근 사각형입니다. 플렉스박스(flexbox) 흐름으로 자식 요소를 배치하고, 넘치는 콘텐츠를 잘라내거나 스크롤하며, 타이포그래피·오버플로·크기 조절 유틸리티를 [텍스트와 글꼴](layout/text.md), [코드](code.md), [수식(TeX)](layout/tex.md)과 공유합니다.

박스의 표면 마감(`Material.*`)과 GPU 픽셀 `Effect`는 [재질과 효과](graphics/materials-and-effects.md)를 참고하세요. 동일한 흐름 모델로 시간축에 액션을 배치하려면 [애니메이션](animation.md)을 참고하세요.

```ebi-demo-open
fn tiles(): List<Element> {
    return [
        <Box w-26 h-full shrink-0 rounded-5 bg-blue3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-purple3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-orange3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-green3/>,
    ]
}

let row_count = 4
let label_height = 15pt
let section_gap = 5pt

fn caption(label: String): Element {
    return <Text text-sm height={label_height} fill="light1">{label}</Text>
}

mut compression = 0
sig row_width = 100% - 42% * compression
sig row_height = 32pt - 6pt * compression
sig column_width = 100% - 18% * compression
sig column_height = row_count * row_height + (row_count - 1) * (label_height + 2 * section_gap)

<Box w-94% h-244 p-10 gap-12 flex-row items-start rounded-xl bg-dark4
    x_align={Align.Center} y_align={Align.Center}>
    <Box w-70% shrink-0 flex-col gap={section_gap}>
        {caption("Fixed gap")}
        <Box width={row_width} height={row_height} p-6 flex-row gap-10 items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Space between")}
        <Box width={row_width} height={row_height} p-6 flex-row justify-between items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Space around")}
        <Box width={row_width} height={row_height} p-6 flex-row justify-around items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Row growth")}
        <Box width={row_width} height={row_height} p-6 gap-10 flex-row rounded-8 bg-dark3>
            <Box w-26 h-full shrink-0 rounded-5 bg-blue3/>
            <Box basis-48 grow h-full rounded-5 bg-purple3/>
            <Box basis-52 flex_grow={2} h-full rounded-5 bg-orange3/>
            <Box w-26 h-full shrink-0 rounded-5 bg-green3/>
        </Box>
    </Box>
    <Box grow flex-col gap={section_gap}>
        {caption("Column growth")}
        <Box width={column_width} height={column_height} p-6 gap-6 flex-col items-center rounded-8 bg-dark3>
            <Box w-26 h-18 shrink-0 rounded-5 bg-blue3/>
            <Box w-26 basis-60 grow rounded-5 bg-purple3/>
            <Box w-26 basis-60 flex_grow={2} rounded-5 bg-orange3/>
            <Box w-26 h-18 shrink-0 rounded-5 bg-green3/>
        </Box>
    </Box>
</Box>

wait(450ms)
animate(compression, to=1, duration=1100ms, ease="smootherstep")
wait(450ms)
animate(compression, to=0, duration=1100ms, ease="smootherstep")
```


## 자식 요소 배치

일반 `Box`는 투명하고 사용 가능한 너비를 채우며 자식 요소를 세로로 쌓습니다. `flex-row`(또는 `flex`)를 추가하면 가로 플렉스 흐름으로, `flex-col`을 추가하면 세로 플렉스 흐름으로 전환됩니다. 명시적인 너비가 없는 플렉스 컨테이너는 내용에 맞춰 줄어들므로 부모 너비 전체를 차지해야 할 때는 `w-full`을 추가하세요.

| 유틸리티 또는 속성 | 효과 |
| --- | --- |
| `flex-row`(`flex`), `flex-col` | 가로 또는 세로 플렉스 방향(`flex_direction`). |
| `gap-8`, `p-16` | 자식 요소 사이 간격(`gap`) 또는 박스 안쪽 여백(`padding`). |
| `items-start`, `items-center`, `items-end` | 교차축 정렬(`align={Align.Center}`). |
| `justify-start`, `justify-center`, `justify-end`, `justify-between`, `justify-around` | 주축 분배(`justify={Justify.SpaceBetween}`). |
| `grow`, `grow-0`, `shrink`, `shrink-0`, `basis-80`, `flex-1`, `flex-none` | 주축 확장, 축소 및 기본 크기(`flex_grow`, `flex_shrink`, `flex_basis`). |
| `flex-wrap` | 공간이 부족할 때 자식 요소를 다음 줄로 줄 바꿈(`wrap=true`). |

## 크기, 정렬 및 위치

```ebi-demo-open
fn tile(width: Length, color: Color): Element {
    return <Box width={width} h-26 shrink-0 rounded-5 fill={color}/>
}

mut wrap_width = 100%

<Box w-94% p-12 gap-7 flex-col items-start rounded-xl bg-dark4
    x_align={Align.Center} y_align={Align.Center}>
    <Text text-sm fill="light1">Fixed, growing, and percentage widths</Text>
    <Box w-full h-42 p-6 gap-6 flex-row rounded-8 bg-dark3>
        <Box w-66 h-full shrink-0 rounded-5 bg-blue4 flex-row items-center justify-center>
            <Text text-sm fill="light1">66pt</Text>
        </Box>
        <Box basis-48 grow h-full rounded-5 bg-purple4 flex-row items-center justify-center>
            <Text text-sm fill="light1">Grow</Text>
        </Box>
        <Box w-28% h-full rounded-5 bg-green5 flex-row items-center justify-center>
            <Text text-sm fill="light1">28%</Text>
        </Box>
    </Box>
    <Text text-sm fill="light1">Wrapping fixed-width tiles</Text>
    <Box width={wrap_width} p-6 gap-6 flex-row flex-wrap rounded-8 bg-dark3>
        {tile(50pt, Color("blue3"))}
        {tile(66pt, Color("purple3"))}
        {tile(42pt, Color("orange3"))}
        {tile(58pt, Color("green3"))}
        {tile(46pt, Color("red3"))}
        {tile(62pt, Color("yellow3"))}
    </Box>
</Box>

wait(600ms)
animate(wrap_width, to=55%, duration=900ms, ease="smootherstep")
wait(600ms)
animate(wrap_width, to=100%, duration=900ms, ease="smootherstep")
```

- `w-240`과 `h-100`은 포인트 단위로 크기를 지정합니다. `w-full`과 `h-full`은 부모 콘텐츠 상자(최상위에서는 캔버스)의 `100%`로 확장되며, 플렉스 행에서 축소를 방지하려면 `shrink-0`을 추가하세요. `w-28%` 같은 백분율 유틸리티도 태그에서 직접 사용할 수 있습니다.
- `x_align={Align.Center}`와 `y_align={Align.End}`는 요소를 슬롯 내부에 기준 정렬하며, `position={[x, y]}`는 길이 또는 백분율만큼 이동시킵니다.
- `absolute`(`position_mode="absolute"`)는 부모 흐름에 공간을 차지하지 않고 요소를 겹쳐 배치합니다(기본값은 `relative`).
- `bg(Color("dark5"))`(반응형 `sig` 색상 포함)를 호출해 장면의 배경색을 설정하고, Shrimply에서 하위 트랙 위에 투명 합성하려면 `bg(Color("transparent"))`를 사용하세요.

## 스타일 유틸리티

XML 태그는 타입이 지정된 요소 매개변수로 직접 변환되는 간결한 유틸리티 속성을 허용합니다. 명시적인 `name={value}` 속성은 항상 유틸리티 기본값을 덮어씁니다.

| 분류 | 유틸리티 | 변환 대상 |
| --- | --- | --- |
| 표면 프리셋 | `card`, `raised`, `pill`, `suggested`, `destructive` | 미리 구성된 `radius`, `fill`, `padding`(`card` = `card_bg_dark` 위 12pt 반경/패딩, `pill` = 완전 원형 반경 + 8pt 패딩). |
| 모서리 반경 | `rounded-none`, `rounded-sm`(4pt), `rounded`(8pt), `rounded-lg`(12pt), `rounded-xl`(18pt), `rounded-full`, `rounded-N` | 포인트 단위 `radius`(또는 `"full"`). `Box`의 `corner_style="continuous"`와 결합하면 스쿼클(squircle) 모서리를 만듭니다. |
| 채우기 및 그라데이션 | `bg-COLOR`, `bg-linear-to-{t,tr,r,br,b,bl,l,tl}` + `from-*` / `via-*` / `to-*` | 단색 `fill` 또는 `LinearGradient`. [색상과 그라데이션](graphics.md#linear-gradients) 참고. |
| 테두리 | `border`(1pt), `border-N`, `border-COLOR` | 포인트 단위 `border_width`와 `border_color`. |
| 크기 및 간격 | `w-N`, `w-N%`, `w-full`, `h-N`, `h-N%`, `h-full`, `basis-N`, `p-N`, `gap-N` | `width`, `height`, `flex_basis`, `padding`, `gap`. |
| 타이포그래피 | `text-sm`(12pt), `text-base`(16pt), `text-lg`(20pt), `text-xl`(24pt), `title`(32pt), `text-COLOR` | `font_size`와 텍스트 `fill`. [텍스트와 글꼴](layout/text.md) 참고. |
| 줄 바꿈 및 오버플로 | `whitespace-*`, `wrap-*`, `overflow-*`, `overflow-x-*`, `overflow-y-*` | 텍스트 줄 바꿈 및 스크롤 클리핑 규칙. |

## 오버플로 및 스크롤

`Box`에 `overflow`(또는 `overflow_x`와 `overflow_y`)를 설정하여 자식 요소를 잘라내고 스크롤 오프셋을 애니메이션할 수 있습니다.

- `"auto"`: 콘텐츠가 넘칠 때만 스크롤바 표시
- `"scroll"`: 항상 스크롤바 표시
- `"hidden"`: 콘텐츠를 잘라내고 스크롤바 없이 코드로 스크롤
- `"visible"`: 자식 요소가 박스 밖으로 넘치는 것을 허용(두 축 모두 `"visible"`이어야 함)

```ebi-demo-open
fn Row(label: String, color: String): Element {
    return <Box shrink-0 p-12 rounded-lg fill={Color(color)}>
        <Text text-lg>{label}</Text>
    </Box>
}

let viewport = <Box w-54% h-52% flex-col p-10 gap-8 rounded-xl bg-card_bg_dark
    overflow-y-auto x_align={Align.Center} y_align={Align.Center}>
    {Row("01 · Start", "blue4")}
    {Row("02 · Keep going", "purple4")}
    {Row("03 · Almost there", "green5")}
    {Row("04 · End", "orange5")}
</Box>
viewport
wait(400ms)
viewport.scroll_to(y=100%, duration=1.3s, ease="smootherstep")
wait(400ms)
viewport.scroll_to(y=0%, duration=1.3s, ease="smootherstep")
```

```ebi-signature
view.scroll_to(
    to?: List<Length, 2> | List<Percent, 2>,
    x?: Length | Percent, y?: Length | Percent,
    line?: Number, range?: CodeRange,
    align: "nearest" | "start" | "center" | "end" = "nearest",
    duration: Duration = 300ms, ease: Easing = "spring"
): Animation
```

두 축 모두에는 `to`, 단일 축에는 `x` 또는 `y`, [코드](code.md) 블록에서는 `line` / `range`(1부터 시작하는 줄 번호)를 전달하세요. 여러 뷰에 `scroll={offset}`을 바인딩하고 `animate(...)`로 `offset`을 애니메이션하면 동기화되어 함께 스크롤됩니다.

## 부착 및 레이아웃 쿼리

다른 요소가 이동하거나 크기가 바뀌거나 회전해도 콜아웃, 배지, 라벨이 고정된 위치를 유지하도록 하려면 `Attach`를 사용하세요.

```ebi-signature
Attach(
    target: Element,
    child: Element,
    at: List<Percent, 2> = [50%, 50%],
    origin: List<Percent, 2> = [50%, 50%],
    offset: List<Length, 2> = [0pt, 0pt]
): Element
```

`Attach(card, badge, at=[50%, 0%], origin=[50%, 100%], offset=[0pt, -6pt])`는 레이아웃과 회전 후의 축 정렬 경계(넘치는 자식 제외)를 기준으로 `badge`의 하단 중앙을 `card`의 상단 중앙보다 6포인트 위에 배치하고 두 요소를 모두 마운트합니다. 상대 이동이 필요할 때는 `child.position`을 0으로 두고 `offset`을 애니메이션하세요. `Attach`와 패닝하는 2D 카메라를 결합한 라이브 데모는 [2D 및 3D 장면](elements/scenes.md#2d-scenes-and-cameras)을 참고하세요.

마운트 전 정적인 초기 레이아웃 기하 정보를 조회하려면(애니메이션 트랙 제외):

| 함수 | 반환값 |
| --- | --- |
| `element_bounds(item, within=group)` | 캔버스 중심 기준의 `{min, max}` 점. |
| `element_anchor(item, at=[50%, 50%], within=group)` | `item` 경계 위의 백분율 앵커 지점. |
| `local_to_world(item, point, within=group)` | `item`의 로컬 좌표(`Box`에서는 좌측 상단 원점)를 캔버스 좌표로 변환. |
| `world_to_local(item, point, within=group)` | 캔버스 좌표를 `item`의 로컬 좌표로 역변환. |

`within`을 생략하면 `item`을 단독으로 배치합니다.
