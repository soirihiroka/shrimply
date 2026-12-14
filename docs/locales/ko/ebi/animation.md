# 애니메이션

Ebi는 [Box](elements/box.md)가 공간에 요소를 배치하는 것과 같은 방식으로 시간 축에 애니메이션을 배치합니다. `Animation`은 자식 요소의 일정을 조율합니다. `gap`, `padding`, `margin`에는 `250ms`와 같은 지속 시간을 사용하며, 도형의 위치에는 여전히 포인트나 백분율을 사용합니다.

```ebi-demo-open
fn caption(x: Percent, title: String): Element {
    return <Text font_size={12pt} font_weight={650} fill="light1" position={[x, 37%]}
        x_align={Align.Center} y_align={Align.Center}>{title}</Text>
}

let rise = [0%, -44%]
let fall = [0%, 44%]

fn bob(item: Element, leg: Duration): Animation {
    return <Animation flow="sequence">
        {item.shift(rise, duration=leg, ease="smootherstep")}
        {item.shift(fall, duration=leg, ease="smootherstep")}
    </Animation>
}

fn square(x: Percent, color: Color): Element {
    return <Box w-32 h-32 rounded-6 fill={color} position={[x, 16%]}
        x_align={Align.Center} y_align={Align.Center} />
}

let blue = square(-33%, Color("blue3"))
let violet = square(-11%, Color("purple3"))
let orange = square(11%, Color("orange2"))
let green = square(33%, Color("green3"))

<Animation>
    {caption(-33%, "Parallel")}
    {caption(-11%, "Sequence")}
    {caption(11%, "Offset")}
    {caption(33%, "Repeat")}
    {blue}{violet}{orange}{green}
</Animation>

<Animation duration={3s}>
    <Animation flow="parallel">
        {bob(blue, 950ms)}
        {blue.rotate_to(180deg, duration=1.9s, ease="linear")}
    </Animation>
    <Animation flow="sequence" padding={150ms} gap={180ms}>
        {violet.shift(rise, duration=650ms, ease="smootherstep")}
        <Animation margin_start={150ms}>
            {violet.rotate_to(180deg, duration=650ms, ease="linear")}
        </Animation>
        {violet.shift(fall, duration=650ms, ease="smootherstep")}
    </Animation>
    <Animation position_mode="absolute" offset={750ms}>
        {bob(orange, 650ms)}
    </Animation>
    {bob(green, 350ms).repeat(4)}
</Animation>
```

파란색과 보라색 정사각형에는 이동 동작과 회전 동작이 별도로 지정되어 있습니다. 파란색 정사각형은 위아래로 움직이는 동시에 회전합니다. 보라색 정사각형은 위로 올라간 뒤 간격과 회전의 앞쪽 여백을 합친 시간만큼 멈추고, 제자리에서 회전한 다음 다시 내려옵니다. 주황색 정사각형은 `750ms`에 시작하고, 초록색 정사각형은 짧은 주기를 네 번 반복합니다. 보라색 정사각형의 `gap`을 `0ms`로 바꾸거나 주황색 정사각형의 `offset`을 `1s`로 바꿔 보세요.

## 흐름과 간격

| 제어 | 타임라인에서의 효과 |
| --- | --- |
| `flow="parallel"` | 기본값으로, 자식 요소들이 함께 실행됩니다. 각 자식은 고유한 지속 시간을 가집니다. 크기가 자동으로 결정되는 그룹은 흐름 내(in-flow)에서 가장 긴 구간에 그룹 자체의 패딩을 더한 길이를 가집니다. |
| `flow="sequence"` | 자식 요소들이 순서대로 재생됩니다. 최상위 애니메이션 문장들도 순서대로 재생됩니다. |
| `gap` | 시퀀스 내에서 인접한 자식 요소들 사이에 시간 간격을 삽입합니다. |
| `padding`, `padding_start`, `padding_end` | 그룹의 시작과 끝에 시간을 확보합니다. `padding`은 양쪽을 모두 설정하며, 시작/끝 전용 속성이 이를 재정의할 수 있습니다. |
| `margin`, `margin_start`, `margin_end` | 부모 흐름 내에서 자식 요소의 앞뒤로 시간을 확보합니다. `margin`은 양쪽을 모두 설정합니다. |
| `wait(500ms)` | 자식 요소 또는 최상위 문장으로 명시적인 일시 정지를 추가합니다. |

두 흐름을 중첩하면 하나의 병렬 그룹 안에 독립적인 시퀀스를 구성할 수 있습니다. 데모에서 파란색 정사각형의 상하 이동은 하나의 시퀀스를 이루고, 회전은 이와 나란히 실행됩니다.

## 고정된 지속 시간 안에서 작업 정렬하기

그룹에 `duration`을 설정하여 시간 창(window)을 지정할 수 있습니다. `justify`를 사용하면 패딩, 간격, 여백을 제외한 후 해당 시간 창 안의 여유 시간을 분배할 수 있습니다. 아래의 각 정사각형은 동일한 상승, 복귀 동작 및 3초의 시간 창을 가집니다.

```ebi-demo-open
type Alignment = "start" | "center" | "end" | "between" | "around" | "evenly"

fn compare(x: Percent, mode: Alignment): Animation {
    let tile = <Box w-22 h-22 rounded-5 bg-blue3 position={[x, 20%]}
        x_align={Align.Center} y_align={Align.Center} />
    return <Animation>
        <Text font_size={10pt} fill="light1" position={[x, 39%]}
            x_align={Align.Center} y_align={Align.Center}>{mode}</Text>
        {tile}
        <Animation flow="sequence" duration={3s} justify={mode}>
            {tile.shift([0%, -50%], duration=550ms, ease="smootherstep")}
            {tile.shift([0%, 50%], duration=550ms, ease="smootherstep")}
        </Animation>
    </Animation>
}

<Animation>
    {compare(-40%, "start")}
    {compare(-24%, "center")}
    {compare(-8%, "end")}
    {compare(8%, "between")}
    {compare(24%, "around")}
    {compare(40%, "evenly")}
</Animation>
```

- `start`, `center`, `end`는 시퀀스 전체를 하나의 블록으로 배치합니다. 병렬 흐름에서는 `center`와 `end`가 각 자식을 시간 창 기준으로 개별 정렬합니다.
- `between`은 모든 여유 시간을 이동 동작 사이에 배치하므로, 해당 정사각형이 위쪽에서 가장 오래 머무릅니다.
- `around`는 바깥쪽 가장자리에 이동 동작 사이 공간의 절반만큼의 여유 시간을 배분합니다. `evenly`는 모든 공간에 동일한 비율을 배분합니다.

## 그룹 크기, 오프셋 및 클리핑

| 제어 | 타임라인에서의 효과 |
| --- | --- |
| `duration="auto"` | 기본값입니다. 그룹의 흐름 내(in-flow) 자식 요소를 기준으로 길이를 측정합니다. |
| `duration="match_parent"` | 패딩과 자식의 여백을 제외한, 길이가 제한된 부모의 콘텐츠 지속 시간을 사용합니다. 부모에는 고정된 지속 시간이나 그 상위 부모로부터 결정된 지속 시간을 지정해야 합니다. |
| `offset` | 자식의 예정된 시작 시점을 앞당기거나 늦춥니다. 상대 위치의 자식은 시퀀스 내 원래 슬롯을 유지합니다. |
| `position_mode="absolute"` | 부모의 콘텐츠 시작 시점에 오프셋과 앞쪽 여백을 더한 위치에 자식을 배치합니다. 부모의 흐름에서 시간을 전혀 차지하지 않습니다. |
| `overflow="hidden"` | 기본값입니다. 자식 동작을 그룹의 시간 창에 맞춰 잘라냅니다. 잘린 이동 동작은 경계에 도달한 시점의 값을 유지합니다. |
| `overflow="visible"` | 상위 시간 제한 범위 내에서 자식이 그룹의 시간 창을 넘어 계속 실행될 수 있도록 합니다. |

파란색 정사각형은 패딩이 적용된 전체 시간 창을 사용하여 위아래로 움직입니다. 보라색 정사각형의 상승 동작은 시퀀스에서 `250ms` 일찍 시작하고, 복귀 동작은 원래 시작 시점을 유지합니다. 주황색 정사각형은 그룹이 끝나는 시점에 내려오는 도중 멈춥니다. 초록색 정사각형은 그룹이 오버플로를 허용하므로 동일한 이동을 끝까지 완료합니다.

```ebi-demo-open
fn marker(x: Percent, color: Color): Element {
    return <Box w-30 h-30 rounded-6 fill={color} position={[x, 18%]}
        x_align={Align.Center} y_align={Align.Center} />
}

fn caption(x: Percent, title: String): Element {
    return <Text font_size={12pt} fill="light1" position={[x, 39%]}
        x_align={Align.Center} y_align={Align.Center}>{title}</Text>
}

let blue = marker(-33%, Color("blue3"))
let purple = marker(-11%, Color("purple3"))
let orange = marker(11%, Color("orange2"))
let green = marker(33%, Color("green3"))
let rise = [0%, -46%]
let fall = [0%, 46%]

fn round_trip(item: Element, clipping: "hidden" | "visible"): Animation {
    return <Animation flow="sequence" duration={1.5s} overflow={clipping}>
        {item.shift(rise, duration=1s, ease="linear")}
        {item.shift(fall, duration=1s, ease="linear")}
    </Animation>
}

<Animation>
    {caption(-33%, "Fill time")}
    {caption(-11%, "Start early")}
    {caption(11%, "Clip")}
    {caption(33%, "Overflow")}
    {blue}{purple}{orange}{green}
</Animation>

<Animation duration={3s} padding={250ms}>
    <Animation duration="match_parent" target={blue}>
        <MoveTo to={Curve(points=[[-33%, 18%], [-33%, -28%], [-33%, 18%]])}
            duration="match_parent" ease="linear" />
    </Animation>
    <Animation flow="sequence" padding_start={250ms} gap={150ms}>
        <Animation offset={-250ms}>
            {purple.shift(rise, duration=750ms, ease="linear")}
        </Animation>
        {purple.shift(fall, duration=750ms, ease="linear")}
    </Animation>
    {round_trip(orange, "hidden")}
    {round_trip(green, "visible")}
</Animation>
```

## 계획 재사용 및 반복하기

`Animation`을 변수에 할당하거나 함수에서 반환한 다음 원하는 재생 위치에 배치할 수 있습니다. 데모의 `bob`은 시퀀스를 반환합니다. `bob(green, 350ms).repeat(4)`는 다른 객체들과 함께 이를 네 번 재생합니다. 유한하고 양수인 주기를 계속 반복 실행하려면 `.repeat(forever)`를 사용하세요. 고정된 상위 시간 창은 무기한 반복을 잘라낼 수 있습니다. 현재 프레임을 무기한 유지하려면 `wait(forever)`를 사용하세요.

## 애니메이션 메서드

요소 또는 요소 목록에 대해 다음 메서드를 호출하세요. 동작은 시작될 때 대상을 표시합니다. 시각 요소를 더 일찍 표시하려면 해당 이름이나 XML을 스크립트에 직접 배치하거나 `Animation`의 자식으로 배치하세요. 필요에 따라 `duration`과 `ease`를 설정하세요. 기본 지속 시간은 `300ms`입니다. 이동 동작의 기본값은 `"spring"`이고, 페이드, 채우기, 나타나기 동작의 기본값은 `"smootherstep"`입니다.

| 메서드 | 효과 |
| --- | --- |
| `move_to([x, y])`, `shift([dx, dy])` | 위치를 설정하거나 오프셋을 더합니다. 길이 단위나 백분율을 사용하세요. |
| `rotate_to(angle)`, `scale_to(number)` | 회전하거나 크기를 조절합니다. `Box`는 결정된 레이아웃 사각형의 중심을 기준으로 회전합니다. |
| `fill_to(color)` | 채우기를 변경합니다. |
| `fade_in()`, `fade_out()` | 불투명도를 애니메이션화합니다. |
| `create()`, `uncreate()` | 벡터 외곽선을 그리거나 지웁니다. |
| `write()`, `unwrite()` | 외곽선을 따라 그리고 채우거나 지웁니다. |
| `grow_from_center()`, `shrink_to_center()` | 크기가 고정되고 가운데 정렬되었으며 회전하지 않은 요소의 크기를 조절합니다. |
| `expand_x(origin=50%)`, `stretch_x_to(number, origin=50%)` | 원점을 기준으로 가로 방향으로 나타내거나 크기를 조절합니다. |
| `ripple()` | Box에서 [누르기 파문 효과](elements/box.md#ripple-effects)를 재생합니다. 기본 지속 시간은 `825ms`입니다. |

[가변 변수](variables.md)를 변경하려면 `animate(input, to=value, duration=1s)`를 사용하세요. [키프레임](types/curves.md)을 따라 애니메이션을 적용하려면 `curve=`를 전달하세요.

## 시각적 검사

화면 밖으로 벗어난 요소를 검출하려면 `assert(inside_canvas(card), at=1s)`를 사용하세요. 그 외의 관계로는 `above`, `below`, `left_of`, `right_of`, `contains`, `overlaps`, `disjoint`, `touches`가 있습니다. 예를 들어 `always(one.above(two))`는 전체 애니메이션을 검사합니다.
