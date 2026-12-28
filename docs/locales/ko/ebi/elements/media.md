# 이미지와 비디오

`<Image>`를 사용하여 비트맵, SVG, 절차적 [텍스처](../graphics/textures.md) 또는 [2D 픽셀 셰이더](../graphics/shaders.md#2d-pixel-shaders)를 표시하고, `<Video>`로 씬 안에 비디오 클립을 레이어로 배치하며, `<QrCode>`로 스캔 가능한 ISO/IEC 18004 QR 코드를 렌더링할 수 있습니다. 세 요소 모두 둥근 모서리 클리핑, `fit` 모드, 레이어별 [GPU 픽셀 `Effect`](../graphics/materials-and-effects.md#gpu-pixel-effects)를 지원합니다.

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

**Inochi2D**

로컬 `.inp` 또는 `.inx` 파일을 Ebi 파일 옆에 배치합니다. 리그의 정확한 매개변수 및 물리 노드 이름을 사용하세요. 다음 예제는 머리를 돌리고 모든 물리 드라이버를 해제한 다음 다시 시작합니다.

```ebi
let avatar = <Inochi2D src="Aka.inx" width={480pt} height={480pt}
    keys={[
        {at: 0s, name: "Head:: Yaw-Pitch", x: -0.7, y: 0},
        {at: 1s, name: "Head:: Yaw-Pitch", x: 0.7, y: 0}
    ]}
    switches={[
        {at: 800ms, node: "*", enabled: false},
        {at: 1500ms, node: "*", enabled: true}
    ]} />
Animation(children=[avatar])
wait(2s)
```

시간은 요소의 재생 클럭을 따릅니다. 값은 리그의 매개변수 범위를 사용합니다. 1차원 매개변수의 경우 `y`를 0으로 설정하세요. 각 트랙은 기본값에서 선형 보간되며 마지막 키 값을 유지합니다. `physics={false}`로 설정하지 않는 한 물리는 기본적으로 활성화되어 시작합니다. 특정 드라이버만 제어하려면 `*`를 드라이버 이름으로 바꾸세요. 마지막으로 적용된 스위치가 우선합니다. 비활성화된 동안 드라이버는 대상 매개변수를 직접 애니메이션할 수 있도록 열어 둡니다.

렌더러는 PNG 및 TGA 텍스처, 파츠, 컴포지트, 메시 그룹 및 단순 진자 물리를 지원합니다. 변형된 메시를 출력 크기에 맞춰 다시 그립니다. 내장 모델 애니메이션과 BC7 텍스처는 지원되지 않습니다.

## QR 코드

`<QrCode>`를 사용하여 선명하고 스캔 가능한 ISO/IEC 18004 QR 코드를 씬에 직접 배치하거나, [`Texture.qr_code`](../graphics/textures.md#creating-and-loading-textures)를 사용하여 합성, 필터 또는 3D 재질에 쓸 `Texture`로 생성할 수 있습니다.

```ebi-demo-open
mut hue = 220deg
sig accent = Oklch(0.32, 0.14, hue)
let qr = <QrCode data="https://shrimply.dev" ec="H" dark={accent} light="light1"
    width={148pt} rounded-lg x_align={Align.Center} y_align={Align.Center}/>

qr
animate(hue, to=340deg, duration=1.8s, ease="smootherstep")
animate(hue, to=220deg, duration=1.8s, ease="smootherstep")
```

```ebi-signature
QrCode(
    data: String,
    ec: "L" | "M" | "Q" | "H" = "M",
    quiet_zone: Number = 4,
    dark: Color = Color("#000000"),
    light: Color = Color("#ffffff"),
    module_size: Number = 1,
    version?: Number,
    mask?: Number,
    boost_ec: Bool = false,
    fit: "contain" | "fill" | "cover" = "contain"
): Element
```

| `ec` | 복원 능력 | 일반적인 용도 |
| --- | --- | --- |
| `"L"` | ~7% | 인쇄나 화면 대비가 선명할 때 가장 작은 심볼. |
| `"M"` | ~15%(기본값) | 밀도와 복원력의 균형을 맞춘 범용 설정. |
| `"Q"` | ~25% | 노이즈나 작은 화면 크기에 대한 높은 내성. |
| `"H"` | ~30% | 최대 중복성으로, 중앙에 배지나 로고를 겹칠 때 유용. |

- `quiet_zone`은 밝은 테두리 여백 너비를 모듈 단위로 설정합니다(기본값 `4`, `0`이면 테두리 없음).
- `dark`와 `light`는 모든 `Color`를 받습니다(XML 태그에서는 `dark="blue5"`, `light="transparent"` 같은 색상 문자열 단축 표기도 가능).
- `module_size`는 각 정사각형 모듈의 픽셀 크기를 설정합니다(기본값 `1`, 최근접 이웃 샘플링으로 선명하게 스케일링됨).
- `version`(`1..40`)과 `mask`(`0..7`)를 생략하면 최소 크기와 최적 마스크가 자동으로 선택됩니다. `boost_ec=true`(또는 태그에서 `boost_ec`만 단독으로)를 전달하면 선택된 버전에 여전히 들어맞는 경우 오류 정정 수준이 자동으로 상향됩니다.
- `fit`의 기본값은 `"contain"`이므로 정사각형이 아닌 영역 안에서도 모듈이 정사각형으로 유지됩니다.
- 모든 QR 옵션은 반응형 시그널을 받을 수 있으며 `Texture.qr_code` 캐시를 공유합니다.
