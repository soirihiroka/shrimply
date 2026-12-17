# 재질과 효과

`material=...`으로 [`Box`](../layout.md)에 물리적 또는 절차적 표면 질감을 입히거나,
`effects=[...]`로 시각 레이어에 렌더링 후 GPU 픽셀 조정을 적용할 수 있습니다.

## 표면 재질

`Box`는 레이아웃 및 모서리 속성과 함께 하나의 `Material`을 받습니다
(매끄러운 스쿼클 모서리에는 `corner_style="continuous"`를 사용하세요):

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
let glass = Material.glass(blur=4pt, refraction=14pt, tint=Color("yellow1").alpha(24%))
let highlight = sheen(sweep=sweep, shade=Color("dark4"), shine=Color("blue1"))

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
        <Text text-sm fill="light1">Marble</Text>
        <Box w-full h-108 rounded-18 corner_style="continuous"
            material={Material.marble(color=Color("green1"), vein=Color("green5"), contrast=0.65)}/>
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Shader</Text>
        <Box w-full h-108 rounded-18 corner_style="continuous" material={Material.shader(shader=highlight)}/>
    </Box>
</Box>

animate(progress, to=1, duration=1.8s, ease="linear")
wait(350ms)
```

| 재질 | 매개변수와 동작 |
| --- | --- |
| `Material.glass(blur?, refraction?, tint?)` | 같은 레이어에 먼저 그려진 내용을 굴절시키고 흐리게 처리하며, 배경 밝기에 반응하는 빛나는 테두리와 베벨을 추가합니다(`blur`와 `refraction`은 포인트 단위, `tint`의 알파가 색조 강도를 결정). |
| `Material.paper(color?, grain?, scale?, seed?)` | 미세한 섬유질과 은은한 그라데이션 노이즈(`grain`은 `0..1`, `scale`은 `0.01..100`). 정수 `seed`는 결정론적으로 반복되며, 소수 `seed`는 인접한 패턴 사이를 부드럽게 크로스페이드합니다. |
| `Material.eggshell(color?, grain?, scale?)` | 입자 아래로 부드러운 톤 변화가 깔린 무광 오돌토돌한 질감으로, `paper`와 `color`, `grain`, `scale`을 공유합니다. |
| `Material.marble(color?, vein?, contrast?, scale?)` | 부드러운 결이 있는 석재(`color`와 `vein`의 기본값은 `light1`과 `light5`, `contrast`는 `0..1`이며 기본값 `0.35`, `scale`은 `0.01..100`). |
| `Material.hatches(color?, density?, angle?, width?, crosshatch?, length?, roughness?)` | 상자의 `fill` 위에 겹쳐 그려지는 잉크 선 다발(기본값: 100pt당 `50`획, 두께 `0.45pt`, 약 `45deg`, `roughness`는 `0..1`, `crosshatch=false`이면 주 방향 하나만 유지). |
| `Material.shader(shader)` | 상자 표면 전체에서 [2D 픽셀 셰이더](shaders.md#2d-pixel-shaders)(`ShaderContext -> Color`)를 평가하며, 바인딩된 `sig` 인자가 바뀔 때 실시간으로 업데이트됩니다. |

### 종이, 에그셸 및 해칭

표면 마감은 해당 `Box`가 이동하거나 회전하더라도 `Box`에 고정된 상태로 함께 움직입니다:

```ebi-demo-open
let blue = Color("blue1")
mut seed = 0
sig animated_paper = Material.paper(color=blue, seed=seed)
let ink = Color("dark4").alpha(72%)

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-156 gap-6 flex-col>
        <Text text-sm fill="light1">Animated paper</Text>
        <Box w-full h-134 rounded-6 material={animated_paper}/>
    </Box>
    <Box flex-1 h-156 gap-6 flex-col>
        <Text text-sm fill="light1">Eggshell</Text>
        <Box w-full h-134 rounded-6 material={Material.eggshell(color=blue)}/>
    </Box>
    <Box flex-1 h-156 gap-6 flex-col>
        <Text text-sm fill="light1">Crosshatch</Text>
        <Box w-full h-134 rounded-6 fill="light2" material={Material.hatches(color=ink)}/>
    </Box>
</Box>

animate(seed, to=2, duration=2.4s, ease="linear")
animate(seed, to=0, duration=2.4s, ease="linear")
```

## GPU 픽셀 효과

[`Image`](../elements/media.md), [`Video`](../elements/media.md#video), `Material`이 적용된 `Box`,
또는 전체 [`Scene3D`](../elements/scenes.md#3d-scenes-and-geometry) 레이어의 `effects=[...]`에
최대 8개의 `Effect` 값을 전달할 수 있습니다. 효과는 GPU에서 목록 순서대로 실행되며
실시간 시그널을 지원합니다:

```ebi-demo-open
let base = Material.marble(color=Color("blue1"), vein=Color("blue5"), contrast=0.75)
mut stops = 0

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-148 gap-6 flex-col>
        <Text text-sm fill="light1">Color correction</Text>
        <Box w-full h-126 rounded-10 material={base}
            effects={[Effect.color_correction(exposure=stops, hue=40deg * stops)]}/>
    </Box>
    <Box flex-1 h-148 gap-6 flex-col>
        <Text text-sm fill="light1">Duotone</Text>
        <Box w-full h-126 rounded-10 material={base}
            effects={[Effect.duotone(shadow=Color("dark5"), highlight=Color("orange2"))]}/>
    </Box>
    <Box flex-1 h-148 gap-6 flex-col>
        <Text text-sm fill="light1">Posterize</Text>
        <Box w-full h-126 rounded-10 material={base}
            effects={[Effect.posterize(levels=5)]}/>
    </Box>
</Box>

animate(stops, to=1.1, duration=1.5s, ease="smootherstep")
animate(stops, to=0, duration=1.5s, ease="smootherstep")
```

| 효과 | 매개변수 |
| --- | --- |
| `Effect.color_correction(...)` | `exposure`(스톱, 기본값 `0`), `gamma`(`1`), `temperature`, `tint`, `brightness`, `contrast`, `hue`(`Angle`, `0deg`), `saturation`(`1`), `value`(`1`). |
| `Effect.invert(amount=1)` | 반전된 RGB 채널 방향으로 블렌딩합니다(`0..1`). |
| `Effect.posterize(levels=6)` | 색상 채널을 이산적인 단계로 양자화합니다. |
| `Effect.duotone(shadow, highlight)` | 휘도를 두 `Color` 끝점 사이에 매핑합니다. |
| `Effect.threshold(threshold=0.5, low, high)` | 휘도 임곗값을 기준으로 픽셀을 `low`와 `high` 색상으로 나눕니다. |
| `Effect.channel_mixer(red, green, blue)` | 3개 요소의 `[r, g, b]` 가중치 목록으로 RGB 출력 채널을 재매핑합니다. |
