# 색상과 그라데이션

Ebi는 지각 색 공간과 디스플레이 색 공간에서 색상을 표현하며, 단색 `Color` 값이나 다중 정지점 `LinearGradient` 채우기로 요소를 그립니다.

```ebi-demo-open
mut amount = 0
let warm = Color("orange3")
let cool = Color("blue3")
sig sample = warm.mix(other=cool, amount=amount, space="oklch")
bg(sample.with_lightness(0.25))

<Box w-full flex-row justify-center gap-12 y_align={Align.Center}>
    <Box w-76 h-76 rounded-lg fill={warm}/>
    <Box w-124 h-76 rounded-lg fill={sample}/>
    <Box w-76 h-76 rounded-lg fill={cool}/>
</Box>
animate(amount, to=1, duration=1.8s, ease="smootherstep")
animate(amount, to=0, duration=1.8s, ease="smootherstep")
```

## 색상 생성자

아래 시그니처에서 `Gamut`은 `"chroma" | "clip" | "error"`를 의미합니다.

```ebi-signature
Color(value: String = "red3"): Color
Rgb(red: Number, green: Number, blue: Number, alpha: Number = 1): Color
Hsl(hue: Angle, saturation: Number, lightness: Number, alpha: Number = 1): Color
Hsv(hue: Angle, saturation: Number, value: Number, alpha: Number = 1): Color
Oklab(lightness: Number, a: Number, b: Number, alpha: Number = 1, gamut: Gamut = "chroma"): Color
Oklch(lightness: Number, chroma: Number, hue: Angle, alpha: Number = 1, gamut: Gamut = "chroma"): Color
```

`Color`는 Adwaita 팔레트 이름(`blue1`–`blue5`, `green1`–`green5`, `yellow1`–`yellow5`, `orange1`–`orange5`, `red1`–`red5`, `purple1`–`purple5`, `brown1`–`brown5`, `light1`–`light5`, `dark1`–`dark5`), CSS 색상 이름, `"#3584e4"` 같은 16진수 문자열, 그리고 `"transparent"`를 받습니다. RGB 채널, 채도, 명도, 명도값(value), 알파는 `0..1` 범위에 있습니다. OKLab의 `a`/`b`는 부호가 있으며, 크로마(chroma)는 음수가 아니고, 각도는 `210deg` 같은 단위를 사용합니다.

## 색상 혼합하기

```ebi-signature
color.mix(
    other: Color,
    amount: Number,
    space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab",
    hue: "shorter" | "longer" | "increasing" | "decreasing" = "shorter",
    gamut: Gamut = "chroma"
): Color
```

`amount`는 `0..1` 범위에서 `other`의 비율입니다(`0`은 `color`를, `1`은 `other`를 반환합니다).

| `space` | 보간 방식 |
| --- | --- |
| `"oklab"` | 지각적 명도와 대립색 축(기본값). |
| `"oklch"` | 지각적 명도, 크로마 및 색조(`hue`가 호의 방향을 선택). |
| `"linear-rgb"` | 물리적 선형 광량(linear-light) RGB 채널. |
| `"srgb"` | 디스플레이 인코딩된 sRGB 채널. |

색역(gamut)을 벗어나는 결과의 경우, `gamut="chroma"`는 명도와 색조를 유지하면서 크로마를 줄이고, `"clip"`은 RGB 채널을 범위 내로 자르며(clamp), `"error"`는 오류를 발생시킵니다.

## 조정 및 변환

```ebi-signature
color.alpha(alpha: Number | Percent): Color
color.with_lightness(lightness: Number, gamut: Gamut = "chroma"): Color
color.with_chroma(chroma: Number, gamut: Gamut = "chroma"): Color
color.with_hue(hue: Angle, gamut: Gamut = "chroma"): Color
color.rotate_hue(angle: Angle, gamut: Gamut = "chroma"): Color
color.over(background: Color): Color
color.luminance(): Number
color.contrast(other: Color): Number
color.distance(other: Color): Number
```

- `alpha`(별칭 `with_alpha`)는 `0..1` 또는 `0%..100%`를 받습니다.
- `with_lightness`, `with_chroma`, `with_hue`, `rotate_hue`는 OKLCH에서 동작합니다.
- `over`는 선형 광량 공간에서 합성하고, `luminance`는 상대적 선형 광량 밝기를 반환하며, `contrast`는 두 불투명 색상 사이의 명암비를 반환하고, `distance`는 유클리드 OKLab 거리를 반환합니다(알파는 무시).

`color.to_rgb()`, `color.to_hsl()`, `color.to_hsv()`, `color.to_oklab()`, 또는 `color.to_oklch()`를 사용해 `Color`를 채널 레코드로 변환할 수 있습니다.

## 선형 그라데이션

`fill`을 받는 요소(`Box`, `Text`, `Path`, `Icon`)는 태그 유틸리티나 명시적인 `fill={LinearGradient(...)}`를 통해 `LinearGradient`도 받을 수 있습니다.

```ebi-demo-open
mut angle = 25deg
sig animated = LinearGradient(
    angle=angle,
    stops=[
        {offset=0, color=Color("blue3")},
        {offset=0.55, color=Color("purple3")},
        {offset=1, color=Color("orange3")},
    ],
)

<Box w-94% flex-row gap-10 justify-center items-center x_align={Align.Center} y_align={Align.Center}>
    <Box flex-1 h-112 rounded-xl bg-linear-to-br from-purple3 via-blue3 via-35% to-green3
        flex-col items-center justify-center>
        <Text text-sm font_weight={650}>Utilities</Text>
    </Box>
    <Box flex-1 h-112 rounded-xl fill={animated}
        flex-col items-center justify-center>
        <Text text-sm font_weight={650}>Animated stops</Text>
    </Box>
    <Box flex-1 h-112 rounded-xl bg-linear-to-r from-orange3
        flex-col items-center justify-center border border-dark2>
        <Text text-sm font_weight={650}>Fade out</Text>
    </Box>
</Box>

animate(angle, to=385deg, duration=3.2s, ease="linear")
```

```ebi-signature
LinearGradient(
    from?: Color,
    to?: Color,
    angle: Angle = 0deg,
    stops?: List<{offset: Number, color: Color}>
): LinearGradient
```

- 두 끝점(`from`과 `to`)이나 `offset`이 `0..1` 범위인 정렬된 `stops` 목록 중 하나를 전달하세요(둘 다 전달할 수 없습니다). `0deg`는 오른쪽을 가리키며 시계 방향으로 증가합니다(`90deg`는 아래쪽).
- XML 태그에서는 하나의 방향 유틸리티(`bg-linear-to-{r,br,b,bl,l,tl,t,tr}` 또는 `bg-gradient-to-*`)를 `from-COLOR`, 선택적 `via-COLOR`, 선택적 `to-COLOR`와 조합합니다.
- `from-N%`, `via-N%`, `to-N%`로 정지점 위치를 지정합니다(`from <= via <= to`). `to-COLOR`를 생략하면 직전 정지점의 투명한 복사본으로 부드럽게 페이드됩니다. 그라데이션 유틸리티와 명시적 `fill=`은 같은 태그에서 함께 사용할 수 없습니다.
