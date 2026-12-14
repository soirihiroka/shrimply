# 이미지와 비디오

비트맵, SVG 또는 절차적 [텍스처](../types/textures.md)를 표시하려면 `<Image>`를 사용하고, 장면에 비디오 클립을 레이어로 배치하려면 `<Video>`를 사용하세요. 둘 다 둥근 모서리 클리핑, `fit` 모드, 레이어별 GPU `Effect`를 지원합니다.

```ebi-demo-open
let flowers = "https://cdn.jsdelivr.net/gh/mdn/shared-assets@bce59dcddb61940e27bb690b1298b1b311a4a7cf/videos/flower.mp4"
let insect = "https://upload.wikimedia.org/wikipedia/commons/0/04/Bumblebee_on_flowers.webm"
let speed: Number<0.25, 3, 0.05> = reflect(1, label="Playback speed")
mut intro = 0.0
mut split = 0.0
mut expand = 0.0
mut outro = 0.0

fn monochrome(amount: Number, red: Number, green: Number, blue: Number): List<Effect> {
    let luma = [0.2126, 0.7152, 0.0722] * amount
    let color = 1.0 - amount
    return amount == 0.0 ? [] : [Effect.channel_mixer(red=[color, 0, 0] + red * luma,
        green=[0, color, 0] + green * luma, blue=[0, 0, color] + blue * luma)]
}

let left = <Video src={flowers} width={100% - 52% * split} height={100% - 18% * split}
    position={[-25% * split, 0%]} radius={18pt * split} opacity={intro * (1.0 - expand)}
    effects={monochrome(split, 0.98, 0.67, 0.36)} fit="cover" offset={500ms} rate={speed} loop={true}/>
let right = <Video src={insect} width={48% + 52% * expand} height={82% + 18% * expand}
    position={[(76% - 51% * split) * (1.0 - expand), 0%]} radius={18pt * (1.0 - expand)} opacity={1.0 - outro}
    effects={monochrome(1.0 - expand, 0.35, 0.85, 0.98)} fit="cover" rate={speed} loop={true}/>

left
animate(intro, to=1.0, duration=650ms, ease="smootherstep")
wait(450ms)
right
animate(split, to=1.0, duration=1.2s, ease="spring")
wait(900ms)
animate(expand, to=1.0, duration=1.3s, ease="spring")
wait(700ms)
animate(outro, to=1.0, duration=650ms, ease="smootherstep")
wait(300ms)
```

[MDN의 꽃 클립](https://github.com/mdn/shared-assets/tree/main/videos) 및 [Роман Рябенко의 호박벌 클립, CC0](https://commons.wikimedia.org/wiki/File:Bumblebee_on_flowers.webm).

## 이미지

`src`에 `Texture`, 로컬 이미지 경로 또는 HTTPS URL을 전달하세요. `<Image>`는 [`Texture`가 디코딩하는 모든 비트맵 형식](../types/textures.md#creating-and-loading-textures)과 SVG 경로 및 URL을 지원합니다.

- 가로세로 비율을 유지하려면 한쪽 크기(`width` 또는 `height`)만 지정하고, 가운데 기준으로 잘라내려면 두 크기를 모두 지정한 뒤 `fit="cover"`를 설정하세요.
- 모서리 둥글기(`radius`, `rounded-lg`, `rounded-full`)는 텍스처와 SVG를 포함해 이미지 자체를 클리핑합니다.

```ebi
<Image src={texture} width={60%} rounded-lg border-1 border-light4 opacity={0.9}/>
```

표시하기 전에 픽셀을 직접 처리하려면 [Texture](../types/textures.md)를 불러오거나 생성하고, 절차적 텍스처를 렌더링하려면 [GPU 함수](../functions.md#gpu-functions)를 사용하세요.

## 비디오

`<Video>` 클립은 해당 레이어가 나타날 때 재생을 시작합니다.

- `offset`은 원본 영상에서 재생을 시작할 타임스탬프를 지정합니다.
- `rate`는 재생 속도의 배율입니다(`1`은 기본 속도, `0.5`는 0.5배속).
- `loop=true`는 클립을 반복 재생합니다. 반복이 꺼져 있으면 레이어의 남은 시간 동안 마지막 프레임이 유지됩니다.
- `Video`는 비디오 프레임만 렌더링하므로 오디오는 Shrimply에서 별도로 추가하세요.
- 로컬 클립에는 `.ebi` 파일 기준 상대 경로를 사용하세요. 브라우저에서 원격 클립을 사용하려면 탐색(seek)이 가능하고 CORS가 활성화되어 있으며 `Content-Range` 헤더가 노출된 HTTPS URL이 필요합니다.

```ebi
<Video src="clips/water.mp4" width={60%} height={50%} fit="cover" rounded-lg
    effects={[Effect.color_correction(exposure=0.3, saturation=0.8)]}/>
wait(4s)
```

## GPU 효과

`effects`는 `Image`, `Video` 또는 `Material` 기반 `Box`를 렌더링한 뒤 GPU 픽셀 효과 목록을 순서대로 실행합니다. 깊이 순서를 유지하려면 픽셀 효과를 [`Scene3D`](scene-3d.md) 레이어 전체에 적용하세요.

```ebi
mut exposure = 0
<Image src={texture} width={60%}
    effects={[Effect.color_correction(exposure=exposure, saturation=0.8), Effect.posterize(levels=12)]}/>
animate(exposure, to=1, duration=1.4s, ease="smootherstep")
```

사용 가능한 효과에는 `Effect.color_correction`(스톱 단위의 `exposure`, 각도 단위의 `hue`, 기본값이 `1`인 `gamma`/`saturation`/`value`), `invert`, `posterize`, `duotone`, `threshold`, `channel_mixer`가 있습니다.
