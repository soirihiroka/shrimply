# 빠른 시작

Ebi(**Expression-based Interpreter**)는 절차적 모션 그래픽과 속성 표현식을
위한 Shrimply의 언어입니다.

```ebi-demo-open
let remote_fonts = reflect(false, label="Remote font")
let sans = remote_fonts ? Font(["Noto Sans JP", "sans-serif"]) : Font(["sans-serif"])
let greeting = reflect("Hello World")
let title = <Text font={sans} font_size={72pt} font_weight={650} fill="light1">{greeting}</Text>

let seed = 51

fn launch_position(rng: Random): List<Percent, 2> {
    let side = rng.choose(0, [-1, 1])
    let x = rng.integer(1, min = 30, max = 55) * 1%
    let offscreen_y = 120%
    return [side * x, offscreen_y]
}

let blue_rng = Random(seed)
let orange_rng = Random(seed + 1)
let paper_rng = Random(seed + 2)
let green_rng = Random(seed + 3)
let eggshell_rng = Random(seed + 4)
let blue_start = launch_position(blue_rng)
let orange_start = launch_position(orange_rng)
let paper_start = launch_position(paper_rng)
let green_start = launch_position(green_rng)
let eggshell_start = launch_position(eggshell_rng)

let glass = Material.glass(blur = 4pt, refraction = 14pt, tint = Color("blue1").alpha(32%))
let paper = Material.paper(color = Color("light2"), grain = 0.7)
let eggshell = Material.eggshell(color = Color("purple1"))
let marble = Material.marble(color = Color("green1"), vein = Color("green5"), contrast = 0.65, scale = 0.7)
let hatches = Material.hatches(color = Color("orange5").alpha(80%))
let rest_radius = 40pt
mut tonal_radius = rest_radius
let blue = <Box position={blue_start} w-126 h-126 rounded-32 corner_style="continuous" material={glass}
    x_align={Align.Center} y_align={Align.Center}/>
let orange = <Box position={orange_start} w-150 h-84 radius={tonal_radius}
    fill="orange1" material={hatches} rotation={-24deg} x_align={Align.Center} y_align={Align.Center}/>
let sheet = <Box position={paper_start} w-114 h-66 rounded-2 material={paper}
    rotation={24deg} x_align={Align.Center} y_align={Align.Center}/>
let green = <Box position={green_start} w-96 h-96 rounded-full material={marble}
    x_align={Align.Center} y_align={Align.Center}/>
let painted = <Box position={eggshell_start} w-92 h-68 rounded-10 material={eggshell}
    x_align={Align.Center} y_align={Align.Center}/>

let shapes = [painted, orange, sheet, green]
shapes.fade_out(duration = 0s)
# Draw the lens above the shapes and keep the title above the lens.
blue.fade_out(duration = 0s)

title.write(duration = 800ms)
wait(550ms)
title.edit("Hello Ebi!", animation = "type", duration = 550ms)

wait(100ms)
if remote_fonts {
    let fonts = [
        Font(["Lobster", "sans-serif"]),
        Font(["Playfair Display", "serif"]),
        Font(["Bricolage Grotesque", "sans-serif"]),
        Font(["Rubik", "sans-serif"])
    ]
    for font in fonts {
        title.edit(font = font)
        wait(100ms)
    }
    title.edit(font = sans)
} else {
    wait(400ms)
}
wait(80ms)

let longest_flight = 880ms
let stagger = 80ms

fn toss(shape: Element, start: List<Percent, 2>, rng: Random, delay: Duration): Animation {
    let flight = rng.integer(3, min = 720, max = longest_flight / 1ms) * 1ms
    let end_x = -start[0] * rng.integer(4, min = 7, max = 11) / 10
    let apex = rng.number(5, min = -32%, max = -15%)
    let turn = rng.number(6, min = -100deg, max = 100deg)
    # Short time handles leave more of the flight near the apex.
    let distance = end_x - start[0]
    let handle_time = flight / 16
    let lift = (apex - start[1]) * 4 / 3
    let path = Curve(keys = [
        Keyframe(time = 0s, value = start, tangents = "manual",
            handle_out = {
                time = handle_time,
                value = [distance / 4, lift]
            }),
        Keyframe(time = flight, value = [end_x, start[1]], tangents = "manual",
            handle_in = {
                time = -handle_time,
                value = [-distance / 8, lift]
            })
    ])
    return <Animation offset={delay}>
        {shape.fade_in(duration = 0s)}
        {shape.move_to(path)}
        {shape.rotate_to(turn, duration = flight, ease = "linear")}
        <Animation offset={flight}>
            {shape.fade_out(duration = 0s)}
        </Animation>
    </Animation>
}

<Animation duration={longest_flight + 3 * stagger}>
    {toss(painted, eggshell_start, eggshell_rng, 0ms)}
    {toss(orange, orange_start, orange_rng, stagger)}
    {toss(sheet, paper_start, paper_rng, 2 * stagger)}
    {toss(green, green_start, green_rng, 3 * stagger)}
    {toss(blue, blue_start, blue_rng, 2 * stagger)}
    <Animation offset={stagger} flow="sequence">
        {animate(tonal_radius, to = 12pt, duration = 230ms)}
        {animate(tonal_radius, to = rest_radius, duration = 430ms)}
    </Animation>
</Animation>
wait(290ms)
title.uncreate(duration = 700ms)
wait(200ms)
```

## 플레이그라운드에서 체험하기

- **Greeting** 컨트롤을 사용하여 시작 텍스트를 변경하거나
  `title.edit("Hello Ebi!", ...)`의 대체 문자열을 수정하세요.
- **Remote font**를 전환하여 제목의 웹 글꼴을 다운로드하고 순환 변경해 보세요.
- `seed`를 변경하여 재현 가능한 다른 발사 방향, 호, 회전 세트를 생성해 보세요.
- `glass`에서 `Color("blue1").alpha(32%)`의 알파 값을 조정하여 파란색 렌즈가
  뒤로 지나가는 도형에 색조를 입히는 강도를 바꿔 보세요.

## 이 장면에서 사용하는 기능

- **리플렉트된 입력과 애니메이션 변수:** `reflect(...)`는
  **Remote font**(명시적 `label` 포함)와 **Greeting**(변수 이름 `greeting`에서
  자동으로 레이블 지정)을 플레이그라운드와 Shrimply의 인스펙터에 노출하며,
  `mut tonal_radius`는 비행 도중 주황색 도형의 모서리 반경을 제어합니다.
  [변수](variables.md)를 참고하세요.
- **결정론적 무작위성:** `Random(seed)`는 렌더링 전반에 걸쳐 재현 가능한 위치,
  지속 시간, 회전을 생성합니다. [무작위 값](types.md#random-values)을 참고하세요.
- **요소와 표면 재질:** `<Text>` 및 `<Box>` 요소는 XML 태그 구문과
  `Material.glass`, `Material.hatches`, `Material.paper`, `Material.eggshell`,
  `Material.marble`을 결합합니다. [표면 재질](elements/box.md#surface-materials)을
  참고하세요.
- **커브와 타임라인 구성:** `toss(...)`는 `Keyframe`으로 구성된 수동 탄젠트
  `Curve`를 만들고 고정된 구간에 걸쳐 병렬로 시차를 두어 배치된 재사용 가능한
  `<Animation>` 그룹을 반환합니다. [커브](types/curves.md)와
  [애니메이션](animation.md)을 참고하세요.

## Shrimply에서 사용하기

스크립트를 `hello.ebi`로 저장하고 비디오 트랙으로 드래그하세요. 파일을 저장하면
클립이 자동으로 다시 로드되며, 리플렉트된 입력이 인스펙터에 표시됩니다.
터미널에서 장면을 확인하거나 렌더링하려면 [Ebi CLI](cli.md)를 참고하세요.

## 다음 단계

1. [구문](syntax.md) — 문, 조건문, `match`, 반복문, 모듈, XML 태그 호출.
2. [변수](variables.md) — `let`, `mut`, `sig` 및 `reflect(...)` 입력.
3. [함수](functions.md) — 권한, 부분 적용, 가드가 있는 절, GPU 함수.
4. [데이터 타입](types.md) — 단위, 컬렉션, DataFrame, SQL, 색상, 커브, 텍스처.
5. [요소](elements.md) 및 [애니메이션](animation.md) — 레이아웃, 미디어, 차트, 3D 장면, 타임라인 구성.
