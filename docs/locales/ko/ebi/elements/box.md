# Box와 레이아웃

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

상자의 크기가 조절될 때 `gap-10`은 첫 번째 행의 타일 간격을 10포인트로 유지합니다.
`justify-between`은 사용 가능한 공간을 타일 사이에 배분합니다. `justify-around`를 사용하면
바깥쪽 여백의 너비가 타일 사이 간격의 절반이 됩니다.

크기 확장(growth) 예시에서 파란색과 초록색 타일은 `shrink-0`을 통해 주축 크기를
유지합니다. 보라색과 주황색 타일은 각자의 `basis-*` 크기에서 시작해 공간이 부족하면
줄어듭니다. 늘어날 공간이 있을 때 주황색은 보라색보다 두 배 더 많은 여유 공간을
차지합니다. 이는 행에서는 너비를, 열에서는 높이를 바꿉니다.

동작이 재생되는 시점을 배치하려면 [애니메이션](../animation.md)을 사용하세요. 애니메이션의 간격(`gap`)과 안쪽 여백(`padding`)에는 지속 시간이 사용됩니다.

## 자식 요소 배치

`Box`는 기본적으로 투명하며 자식 요소를 세로로 쌓습니다. 일반 `Box`는 사용 가능한 너비를 가득 채우고 높이는 자식 요소에 맞춥니다. 가로 흐름에는 `flex-row`를, 세로 플렉스 흐름에는 `flex-col`을 사용하세요. 너비가 지정되지 않은 플렉스 상자는 사용 가능한 너비 안에서 내용물에 맞춰 크기가 정해집니다. 해당 공간을 가득 채우려면 `w-full`을 추가하세요.

| 유용한 속성 | 효과 |
| --- | --- |
| `gap-8`, `p-16` | 자식 요소 사이나 콘텐츠 주위에 여백을 추가합니다. |
| `items-start`, `items-center`, `items-end` | 교차축을 따라 자식 요소를 정렬합니다. |
| `justify-start`, `justify-center`, `justify-end`, `justify-between`, `justify-around` | 주축 흐름을 따라 자식 요소를 배분합니다. |
| `grow`, `shrink`, `basis-80` | 자식 요소가 사용 가능한 공간을 사용하는 방식을 제어합니다. |
| `flex-wrap` | 자식 요소의 공간이 부족할 때 새로운 행이나 열을 시작합니다. |

## 요소 크기 조정 및 배치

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

첫 번째 타일은 66포인트 너비를 유지합니다. 두 번째 타일은 48포인트 기준 크기에서 시작해 여유 공간만큼 늘어납니다. 세 번째 타일은 행 콘텐츠 너비의 28%에서 시작합니다. 두 번째 행에서는 컨테이너가 좁아짐에 따라 `flex-wrap`이 타일을 새 줄로 내립니다.

포인트 단위로 크기를 설정하려면 `w-240`이나 `h-100`을 사용하세요. Tailwind와 마찬가지로 `w-full`은 `width={100%}`의 축약형입니다. 패딩을 제외한 부모의 콘텐츠 너비를 사용하거나, 최상위 요소인 경우 캔버스 너비를 사용합니다. 플렉스 행에서는 형제 요소와 공간을 나누기 위해 크기가 줄어들 수 있습니다. 항목이 전체 너비를 유지해야 할 때는 `shrink-0`을 사용하세요.

다른 백분율을 지정하려면 `width={60%}`를 사용하고, 부모에 설정된 높이를 채우려면 `h-full`을 사용하세요. 명시적인 속성은 유틸리티 속성보다 우선합니다.

요소 자체를 정렬하려면 `x_align={Align.Center}` 또는 `y_align={Align.End}`를 사용하세요. `position={[x, y]}`는 요소의 위치를 오프셋합니다. `absolute`가 적용된 자식 요소는 흐름에서 공간을 차지하지 않고 형제 요소 위에 겹쳐 배치할 수 있습니다. 내용이 잘리고 스크롤 가능한 상자에 대해서는 [스크롤](#scrolling)을 참고하세요.

## 표면 재질

`Box`는 일반적인 레이아웃 속성과 함께 `material`을 받을 수 있습니다.
`corner_style="continuous"`는 각 직선 모서리에서 둥근 모서리로 이어지는 전환을
부드럽게 만듭니다.

```ebi-demo-open
fn<sig> sheen(ctx: ShaderContext, sig sweep: Number, shade: Color, shine: Color): Color {
    let light = max(0, 1 - 4 * abs(ctx.u - 0.45 * ctx.v - sweep))
    return Rgb(
        lerp(shade.to_rgb().red, shine.to_rgb().red, light),
        lerp(shade.to_rgb().green, shine.to_rgb().green, light),
        lerp(shade.to_rgb().blue, shine.to_rgb().blue, light),
    )
}

mut progress = 0.12
sig sweep = -0.42 + 1.46 * progress
let glass = Material.glass(blur = 4pt, refraction = 14pt, tint = Color("yellow1").alpha(24%))
let press_example = <Box w-full h-108 rounded-18 corner_style="continuous" fill="purple5"/>
let highlight = sheen(sweep = sweep, shade = Color("dark4"), shine = Color("blue1"))

<Box w-full h-full p-14 gap-10 flex-row items-center fill="dark4">
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Glass</Text>
        <Box w-full h-108 rounded-14 flex-row items-center justify-center fill="dark3" overflow="hidden">
            <Box absolute w-full h-full p-6 gap-5 flex-row>
                <Box flex-1 h-full rounded-3 fill="orange1"/>
                <Box flex-1 h-full rounded-3 fill="blue2"/>
                <Box flex-1 h-full rounded-3 fill="green1"/>
                <Box flex-1 h-full rounded-3 fill="purple2"/>
                <Box flex-1 h-full rounded-3 fill="yellow1"/>
            </Box>
            <Box w-76% h-66% rounded-18 corner_style="continuous" material={glass}/>
        </Box>
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Press ripple</Text>
        {press_example}
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Shader</Text>
        <Box w-full h-108 rounded-18 corner_style="continuous" material={Material.shader(shader = highlight)}/>
    </Box>
</Box>

<Animation flow="parallel">
    {press_example.ripple(tint = Color("purple1").alpha(85%), origin = [0.27, 0.58], grain = 0.65)}
    {animate(progress, to = 1, duration = 1.8s, ease = "linear")}
</Animation>
wait(350ms)
```

- `Material.glass`는 같은 레이어에서 이전에 그려진 내용을 샘플링하여 배경을
  굴절시키고 흐리게 만듭니다. 밝은 테두리와 어두운 베벨은 색조가 적용된 배경의
  밝기에 반응합니다. `blur`는 포인트 단위의 가우시안 표준 편차로 설정하고,
  `refraction`은 포인트 단위의 최대 굴절량으로 설정하세요. 강도를 조절하려면
  색조의 알파값을 변경하세요.
- `Material.shader`는 상자 표면에서 GPU 함수를 직접 실행합니다.
  바인딩된 `sig` 인수는 시그널이 변경될 때 셰이더를 업데이트합니다.
  `ShaderContext` 필드에 대해서는 [GPU 함수](../functions.md#gpu-functions)를 참고하세요.

### 종이

`Material.paper`는 매끄러운 시트 위에 미세한 섬유질과 은은한 그라데이션 노이즈를
표현합니다. 시트의 기본 톤은 `color`로, 질감 강도는 `0`에서 `1` 사이의 `grain`으로,
질감 크기는 `0.01`에서 `100` 사이의 `scale`로 설정하세요. 이 마감은 상자와 함께
이동하고 회전합니다.

반복 가능한 패턴을 만들려면 `seed`를 정수로 설정하세요. 소수점 시드는 인접한 패턴을
혼합합니다. 아래의 파란색 종이는 `seed`를 0에서 2까지 왕복 애니메이션합니다.

```ebi-demo-open
let white = Material.paper()
let blue = Color("blue1")
mut seed = 0
sig blue_paper = Material.paper(color = blue, seed = seed)

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Paper</Text>
        <Box w-full h-144 rounded-4 material={white}/>
    </Box>
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Blue paper</Text>
        <Box w-full h-144 rounded-4 material={blue_paper}/>
    </Box>
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Eggshell</Text>
        <Box w-full h-144 rounded-4 material={Material.eggshell(color = blue)}/>
    </Box>
</Box>

animate(seed, to = 2, duration = 3s, ease = "linear")
animate(seed, to = 0, duration = 3s, ease = "linear")
```

### 에그셸

`Material.eggshell`은 표면에 미세한 자갈 같은 질감을 주며, 입자 아래에 부드러운
톤 변화를 더합니다. 오른쪽 견본은 옆의 종이와 동일한 파란색을 사용합니다. 에그셸은
종이와 같은 `color`, `grain`, `scale` 제어 속성을 받습니다.

### 대리석

`Material.marble`은 부드러운 결이 있는 석재를 그립니다. `color`와 `vein`의 기본값은
Adwaita `light1`과 `light5`입니다. `contrast`는 결의 강도를 0에서 1 사이로 설정하며
기본값은 0.35입니다. `scale`은 패턴 크기를 0.01에서 100 사이로 설정하며 값이 클수록
간격이 넓어집니다. 상자가 이동하거나 회전해도 결은 상자에 고정되어 유지됩니다.

```ebi-demo-open
let cool = Material.marble(color = Color("blue1"), vein = Color("blue5"), contrast = 0.65)

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Marble</Text>
        <Box w-full h-128 rounded-8 material={Material.marble()}/>
    </Box>
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Blue marble</Text>
        <Box w-full h-128 rounded-8 material={cool}/>
    </Box>
</Box>
```

### 해칭

`Material.hatches`는 상자의 채우기 위에 미세한 잉크 획 다발을 겹쳐 그립니다.
기본 설정은 `45deg` 부근의 다양한 방향으로 100포인트당 0.45포인트 두께의 획 50개를
배치합니다. 간격을 조절하려면 `density`를, 두께를 조절하려면 `width`를, 획 다발의
크기를 조절하려면 `length`를 변경하세요. `roughness`는 0에서 1 사이에서 획 방향의
변화를 조절합니다. 단일 방향 세트만 사용하려면 `crosshatch = false`로 설정하세요.

```ebi-demo-open
let ink = Color("dark4").alpha(72%)
<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Crosshatch</Text>
        <Box w-full h-128 rounded-8 fill="light2" material={Material.hatches(color = ink)}/>
    </Box>
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">One main angle</Text>
        <Box w-full h-128 rounded-8 fill="light2"
            material={Material.hatches(color = ink, crosshatch = false)}/>
    </Box>
</Box>
```

## 리플 효과

`box.ripple()`은 상자 위에서 일시적인 누름 물결 효과를 재생합니다. 시작 위치는
`origin`이며 기본값은 중앙입니다. 왼쪽 상단은 `[0, 0]`, 오른쪽 하단은 `[1, 1]`을
사용하세요. 색상을 바꾸려면 `tint`를 설정하고, 가장자리 반짝임을 없애려면
`grain=0`으로 설정하세요.

기본 효과는 Android의 `fast_out_slow_in` 누름과 선형 해제를 사용하여 `825ms` 동안
지속됩니다. 두 단계를 함께 배율 조정하려면 `duration`을 설정하거나, 전체 효과에 걸쳐
물결을 제어하려면 `ease`를 지정하세요. 이징(easing)은 `"linear"` 같은 이름이나
정규화된 시간을 0에서 1 사이의 물결 진행률로 매핑하는 스칼라 [Curve](../types/curves.md)를
사용할 수 있습니다.

## 스크롤

`Box`에 `overflow`(또는 `overflow_x`와 `overflow_y`)를 설정하면 자식 요소를 자르고
스크롤 위치를 애니메이션할 수 있습니다:

- `"auto"` — 콘텐츠가 넘칠 때 스크롤바를 표시합니다
- `"scroll"` — 항상 스크롤바를 표시합니다
- `"hidden"` — 콘텐츠를 자르고 프로그래밍 방식으로 스크롤합니다
- `"visible"` — 자식 요소가 상자 밖으로 넘치도록 허용합니다(두 축 모두 `"visible"`이어야 함)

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

양축 모두에는 `to`를, 단일 축에는 `x` 또는 `y`를 사용하거나, [Code](../code.md)와 함께
`line` / `range`를 사용하세요(줄 번호는 1부터 시작합니다). 여러 뷰에 `scroll={offset}`을
설정하고 `animate(...)`로 `offset`을 애니메이션하면 동기화되어 함께 스크롤됩니다.
