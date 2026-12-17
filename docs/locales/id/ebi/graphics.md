# Warna dan Gradien

Ebi merepresentasikan warna dalam ruang warna perseptual dan tampilan, serta mewarnai elemen menggunakan nilai `Color` solid atau isian `LinearGradient` multi-titik henti.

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

## Konstruktor warna

Dalam tanda tangan (*signature*) di bawah ini, `Gamut` mewakili `"chroma" | "clip" | "error"`.

```ebi-signature
Color(value: String = "red3"): Color
Rgb(red: Number, green: Number, blue: Number, alpha: Number = 1): Color
Hsl(hue: Angle, saturation: Number, lightness: Number, alpha: Number = 1): Color
Hsv(hue: Angle, saturation: Number, value: Number, alpha: Number = 1): Color
Oklab(lightness: Number, a: Number, b: Number, alpha: Number = 1, gamut: Gamut = "chroma"): Color
Oklch(lightness: Number, chroma: Number, hue: Angle, alpha: Number = 1, gamut: Gamut = "chroma"): Color
```

`Color` menerima nama palet Adwaita (`blue1`–`blue5`, `green1`–`green5`, `yellow1`–`yellow5`, `orange1`–`orange5`, `red1`–`red5`, `purple1`–`purple5`, `brown1`–`brown5`, `light1`–`light5`, `dark1`–`dark5`), nama warna CSS, string heksadesimal seperti `"#3584e4"`, dan `"transparent"`. Kanal RGB, saturasi, kecerahan (*lightness*), nilai (*value*), dan alfa berada dalam rentang `0..1`. Nilai `a`/`b` OKLab bertanda, kroma bernilai non-negatif, dan sudut menggunakan satuan seperti `210deg`.

## Mencampur warna

```ebi-signature
color.mix(
    other: Color,
    amount: Number,
    space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab",
    hue: "shorter" | "longer" | "increasing" | "decreasing" = "shorter",
    gamut: Gamut = "chroma"
): Color
```

`amount` adalah porsi dari `other` dalam `0..1` (`0` mengembalikan `color`, `1` mengembalikan `other`).

| `space` | Interpolasi |
| --- | --- |
| `"oklab"` | Kecerahan perseptual dan sumbu warna berlawanan (bawaan). |
| `"oklch"` | Kecerahan perseptual, kroma, dan rona (`hue` memilih arah busur). |
| `"linear-rgb"` | Kanal RGB cahaya linear fisik. |
| `"srgb"` | Kanal sRGB terenkode untuk tampilan. |

Untuk hasil di luar gamut, `gamut="chroma"` mengurangi kroma sambil mempertahankan kecerahan dan rona, `"clip"` menjepit (*clamp*) kanal RGB, dan `"error"` gagal.

## Penyesuaian dan konversi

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

- `alpha` (alias `with_alpha`) menerima `0..1` atau `0%..100%`.
- `with_lightness`, `with_chroma`, `with_hue`, dan `rotate_hue` beroperasi di ruang OKLCH.
- `over` melakukan komposisi dalam cahaya linear; `luminance` mengembalikan kecerahan cahaya linear relatif; `contrast` mengembalikan rasio kontras antara dua warna buram; `distance` mengembalikan jarak OKLab Euklides (mengabaikan alfa).

Konversikan `Color` ke rekaman kanal dengan `color.to_rgb()`, `color.to_hsl()`, `color.to_hsv()`, `color.to_oklab()`, atau `color.to_oklch()`.

## Gradien linear

Elemen yang menerima `fill` (`Box`, `Text`, `Path`, `Icon`) juga menerima `LinearGradient`, baik melalui utilitas tag maupun `fill={LinearGradient(...)}` secara eksplisit.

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

- Berikan dua titik ujung (`from` dan `to`) atau daftar `stops` terurut dengan `offset` dalam `0..1` (bukan keduanya). `0deg` mengarah ke kanan dan bertambah searah jarum jam (`90deg` mengarah ke bawah).
- Pada tag XML, kombinasikan satu utilitas arah (`bg-linear-to-{r,br,b,bl,l,tl,t,tr}` atau `bg-gradient-to-*`) dengan `from-COLOR`, `via-COLOR` opsional, dan `to-COLOR` opsional.
- Atur posisi titik henti dengan `from-N%`, `via-N%`, dan `to-N%` (`from <= via <= to`). Menghilangkan `to-COLOR` membuat warna memudar mulus ke salinan transparan dari titik henti sebelumnya. Utilitas gradien dan `fill=` eksplisit tidak dapat digabungkan pada tag yang sama.
