# Warna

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

Contoh warna di tengah bergerak di antara dua warna tetap. Sinyal yang sama memberi latar belakang warnanya pada kecerahan (*lightness*) yang lebih rendah. Ubah ruang pencampuran ke `"srgb"` atau `"oklab"` lalu bandingkan titik tengahnya.

## Konstruktor

Dalam tanda tangan (*signature*), `Gamut` menyingkat `"chroma" | "clip" | "error"`.

```ebi-signature
Color(value: String = "red3"): Color
Rgb(red: Number, green: Number, blue: Number, alpha: Number = 1): Color
Hsl(hue: Angle, saturation: Number, lightness: Number, alpha: Number = 1): Color
Hsv(hue: Angle, saturation: Number, value: Number, alpha: Number = 1): Color
Oklab(lightness: Number, a: Number, b: Number, alpha: Number = 1, gamut: Gamut = "chroma"): Color
Oklch(lightness: Number, chroma: Number, hue: Angle, alpha: Number = 1, gamut: Gamut = "chroma"): Color
```

`Color` menerima nama Adwaita/CSS dan string warna CSS, seperti `"blue3"`, `"#3584e4"` atau `"transparent"`. RGB, saturasi, kecerahan (*lightness*), nilai (*value*), dan alfa berada dalam rentang 0..1. Nilai `a`/`b` OKLab bertanda; kroma bernilai non-negatif. Sudut menggunakan satuan seperti `210deg`.

## Mencampur dua warna

Panggil pada nilai `Color`:

```ebi-signature
color.mix(
    other: Color,
    amount: Number,
    space: "oklab" | "oklch" | "linear-rgb" | "srgb" = "oklab",
    hue: "shorter" | "longer" | "increasing" | "decreasing" = "shorter",
    gamut: "chroma" | "clip" | "error" = "chroma"
): Color
```

`amount` adalah porsi dari `other`: 0 mengembalikan `color`, 1 mengembalikan `other`; 0.5 mencampur tepat di tengah. Nilainya harus berada dalam rentang 0..1.

`space` memilih bagaimana warna antara dihitung

| Nilai | Arti |
| --- | --- |
| `"oklab"` | Mencampur kecerahan perseptual dan sumbu warna; bawaan. |
| `"oklch"` | Mencampur kecerahan, kroma, dan rona (*hue*); `hue` memilih jalur sudut. |
| `"linear-rgb"` | Mencampur kanal RGB dalam cahaya linear. |
| `"srgb"` | Mencampur kanal RGB tampilan terenkode secara langsung. |

Untuk warna di luar tampilan sRGB, `gamut="chroma"` mengurangi kroma sambil mempertahankan kecerahan dan rona, `"clip"` menjepit (*clamp*) kanal RGB, dan `"error"` gagal. Opsi yang sama berlaku untuk konstruktor dan penyesuaian OKLab/OKLCH.

## Menyesuaikan dan mengukur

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

`Color("blue1").alpha(50%)` mengatur opasitas menjadi setengahnya. Argumennya menerima angka dari 0 hingga 1 atau persentase dari 0% hingga 100%. `with_alpha` adalah aliasnya.

Penyesuaian perseptual menggunakan OKLCH. `over` melakukan komposisi dalam cahaya linear. `luminance` adalah kecerahan cahaya linear relatif; `contrast` mengembalikan rasio kontras dan memerlukan warna buram (*opaque*). `distance` adalah jarak OKLab Euklides, tidak termasuk alfa.

## Konversi

Setiap metode mengembalikan rekaman dengan bidang-bidang yang tercantum:

```ebi-signature
color.to_rgb(): {red: Number, green: Number, blue: Number, alpha: Number}
color.to_hsl(): {hue: Angle, saturation: Number, lightness: Number, alpha: Number}
color.to_hsv(): {hue: Angle, saturation: Number, value: Number, alpha: Number}
color.to_oklab(): {lightness: Number, a: Number, b: Number, alpha: Number}
color.to_oklch(): {lightness: Number, chroma: Number, hue: Angle, alpha: Number}
```

Operasi warna menerima sinyal; lihat [Variabel](../variables.md). Palet tekstur menggunakan aturan pencampuran yang sama; lihat [Tekstur](textures.md).
