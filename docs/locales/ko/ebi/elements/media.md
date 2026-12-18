# 이미지와 비디오

`<Image>`를 사용하여 비트맵, SVG, 절차적 [텍스처](../graphics/textures.md) 또는 [2D 픽셀 셰이더](../graphics/shaders.md#2d-pixel-shaders)를 표시하고, `<Video>`를 사용하여 씬 안에 비디오 클립을 레이어로 배치할 수 있습니다. 두 요소 모두 둥근 모서리 클리핑, `fit` 모드, 레이어별 [GPU 픽셀 `Effect`](../graphics/materials-and-effects.md#gpu-pixel-effects)를 지원합니다.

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

`src`에 `Texture`, `ShaderTexture(...)`, `.ebi` 파일 기준 상대 경로 또는 HTTPS URL을 전달하세요. `<Image>`는 [`Texture`가 디코딩하는 모든 비트맵 형식](../graphics/textures.md#creating-and-loading-textures)과 SVG 파일 및 URL을 지원합니다.

- `width` 또는 `height` 중 하나를 설정하면 가로세로 비율이 유지되며, 둘 다 설정하고 `fit="cover"`를 사용하면 가운데 기준으로 잘라냅니다.
- 모서리 둥글기(`radius`, `rounded-lg`, `rounded-full`)는 텍스처, 비트맵, SVG 모두에 동일하게 클리핑을 적용합니다.

```ebi
<Image src={texture} width={60%} rounded-lg border-1 border-light4 opacity={0.9}/>
```

### SVG의 일부 애니메이션하기

그릴 수 있는 SVG 요소나 그룹의 `id`(`#` 제외)를 대상으로 `part="needle"`을 지정하면 해당 하위 트리만 렌더링하고, `exclude="needle"`을 지정하면 그 외 모든 부분을 렌더링합니다. 두 레이어 모두 SVG의 viewBox, 상위 변환, 마스크, 클립을 유지하며 이미지 프레임의 중심을 기준으로 회전합니다(이 [다이얼 SVG](../../img/ebi-dial.svg) 참고):

```ebi-demo-open
let dial = "https://raw.githubusercontent.com/soirihiroka/shrimply/main/docs/source/img/ebi-dial.svg"
let hand = <Image src={dial} part="needle" width={180pt} rotation={-125deg}
    x_align={Align.Center} y_align={Align.Center}/>
<Image src={dial} exclude="needle" width={180pt} x_align={Align.Center} y_align={Align.Center}/>
hand.rotate_to(95deg, duration=1.6s, ease="smootherstep")
hand.rotate_to(35deg, duration=900ms)
wait(400ms)
hand.rotate_to(-125deg, duration=900ms, ease="smootherstep")
```

각 `<Image>`는 주 그리기 트리에서 고유한 `id`를 최대 하나만 선택할 수 있습니다(`<defs>` 내부의 ID나 없거나 중복된 ID는 준비 단계에서 실패합니다).

## 비디오

`<Video>` 레이어는 타임라인에 마운트되면 재생을 시작합니다.

- `offset`은 원본 미디어에서 시작할 타임스탬프를 선택합니다.
- `rate`는 재생 속도를 조절합니다(`1`은 정상 속도, `0.5`는 절반 속도).
- `loop=true`는 계속 반복 재생하며, `false`이면 마지막 프레임이 유지됩니다.
- `<Video>`는 시각적 프레임만 렌더링합니다. 사운드트랙 오디오는 Shrimply의 오디오 트랙에 배치하세요.
- 브라우저에서 원격 클립을 사용하려면 CORS가 활성화되고 `Content-Range`가 노출된 탐색 가능한(seekable) HTTPS URL이 필요합니다.

```ebi
<Video src="clips/water.mp4" width={60%} height={50%} fit="cover" rounded-lg
    effects={[Effect.color_correction(exposure=0.3, saturation=0.8)]}/>
wait(4s)
```
