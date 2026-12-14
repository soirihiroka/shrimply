# 색상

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

가운데 색상 견본은 두 고정된 색상 사이를 이동합니다. 동일한 신호가 더 낮은 명도로 배경에 색상을 부여합니다. 혼합 공간을 `"srgb"`나 `"oklab"`으로 변경하여 중간 지점을 비교해 보세요.

## 생성자

시그니처에서 `Gamut`은 `"chroma" | "clip" | "error"`의 축약 표기입니다.

```ebi-signature
Color(value: String = "red3"): Color
Rgb(red: Number, green: Number, blue: Number, alpha: Number = 1): Color
Hsl(hue: Angle, saturation: Number, lightness: Number, alpha: Number = 1): Color
Hsv(hue: Angle, saturation: Number, value: Number, alpha: Number = 1): Color
Oklab(lightness: Number, a: Number, b: Number, alpha: Number = 1, gamut: Gamut = "chroma"): Color
Oklch(lightness: Number, chroma: Number, hue: Angle, alpha: Number = 1, gamut: Gamut = "chroma"): Color
```

`Color`는 `"blue3"`, `"#3584e4"`, `"transparent"`와 같은 Adwaita/CSS 색상 이름 및 CSS 색상 문자열을 받습니다. RGB, 채도, 명도, 명도값(value) 및 알파는 0..1 범위에 있습니다. OKLab의 `a`/`b`는 부호가 있으며, 크로마(chroma)는 음수가 아닙니다. 각도는 `210deg`와 같은 단위를 사용합니다.

## 두 색상 혼합하기

`Color` 값에서 호출합니다.

```ebi-signature
color.mix(
    other: Color,
    amount: Number,
    space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab",
    hue: "shorter" | "longer" | "increasing" | "decreasing" = "shorter",
    gamut: "chroma" | "clip" | "error" = "chroma"
): Color
```

`amount`는 `other`의 비율입니다. 0은 `color`를 반환하고, 1은 `other`를 반환하며, 0.5는 절반씩 혼합합니다. 이 값은 0..1 범위여야 합니다.

`space`는 중간 색상을 계산하는 방식을 선택합니다.

| 값 | 의미 |
| --- | --- |
| `"oklab"` | 지각적 명도와 색상 축을 혼합합니다(기본값). |
| `"oklch"` | 명도, 크로마 및 색조를 혼합합니다. `hue`는 각도 경로를 선택합니다. |
| `"linear-rgb"` | 선형 광량(linear light) 공간에서 RGB 채널을 혼합합니다. |
| `"srgb"` | 인코딩된 디스플레이 RGB 채널을 직접 혼합합니다. |

디스플레이 sRGB 영역을 벗어나는 색상의 경우, `gamut="chroma"`는 명도와 색조를 유지하면서 크로마를 줄이고, `"clip"`은 RGB 채널을 범위 내로 자르며(clamp), `"error"`는 오류를 발생시킵니다. 동일한 옵션이 OKLab/OKLCH 생성자와 조정 함수에도 적용됩니다.

## 조정 및 측정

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

`Color("blue1").alpha(50%)`는 불투명도를 절반으로 설정합니다. 인수는 0에서 1 사이의 숫자 또는 0%에서 100% 사이의 백분율을 받습니다. `with_alpha`는 별칭입니다.

지각적 조정은 OKLCH를 사용합니다. `over`는 선형 광량 공간에서 합성합니다. `luminance`는 상대적 선형 광량 밝기이며, `contrast`는 명암비를 반환하고 불투명한 색상이 필요합니다. `distance`는 알파를 제외한 유클리드 OKLab 거리입니다.

## 변환

각 메서드는 나열된 필드를 포함하는 레코드를 반환합니다.

```ebi-signature
color.to_rgb(): {red: Number, green: Number, blue: Number, alpha: Number}
color.to_hsl(): {hue: Angle, saturation: Number, lightness: Number, alpha: Number}
color.to_hsv(): {hue: Angle, saturation: Number, value: Number, alpha: Number}
color.to_oklab(): {lightness: Number, a: Number, b: Number, alpha: Number}
color.to_oklch(): {lightness: Number, chroma: Number, hue: Angle, alpha: Number}
```

색상 연산은 신호(signal)를 받을 수 있습니다. 자세한 내용은 [변수](../variables.md)를 참고하세요. 텍스처 팔레트도 동일한 혼합 규칙을 사용합니다. 자세한 내용은 [텍스처](textures.md)를 참고하세요.
