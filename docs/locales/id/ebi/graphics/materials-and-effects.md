# Material dan Efek

Berikan [`Box`](../layout.md) hasil akhir fisik atau prosedural dengan `material=...`,
atau tambahkan penyesuaian piksel GPU pascarender ke lapisan visual dengan `effects=[...]`.

## Material permukaan

Sebuah `Box` menerima satu `Material` bersama atribut tata letak dan sudutnya
(gunakan `corner_style="continuous"` untuk sudut squircle yang halus):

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

| Material | Parameter dan perilaku |
| --- | --- |
| `Material.glass(blur?, refraction?, tint?)` | Membiaskan dan memburamkan gambar sebelumnya pada lapisan yang sama, dengan tepi bercahaya dan bevel yang bereaksi terhadap kecerahan latar belakang (`blur` dan `refraction` dalam poin; alpha `tint` menentukan kekuatan pewarnaan). |
| `Material.paper(color?, grain?, scale?, seed?)` | Serat halus dan derau gradien lembut (`grain` pada `0..1`, `scale` pada `0.01..100`). Nilai `seed` bilangan bulat berulang secara deterministik; nilai `seed` pecahan memadukan pola yang berdekatan secara halus. |
| `Material.eggshell(color?, grain?, scale?)` | Hasil akhir matte bertekstur halus dengan variasi nada lembut di bawah butiran, berbagi `color`, `grain`, dan `scale` dengan `paper`. |
| `Material.marble(color?, vein?, contrast?, scale?)` | Batu berurat lembut (`color` dan `vein` bawaannya `light1` dan `light5`; `contrast` pada `0..1`, bawaan `0.35`; `scale` pada `0.01..100`). |
| `Material.hatches(color?, density?, angle?, width?, crosshatch?, length?, roughness?)` | Kumpulan guratan tinta saling tumpang tindih yang digambar di atas `fill` kotak (bawaan: `50` guratan per 100pt, lebar `0.45pt`, sekitar `45deg`; `roughness` pada `0..1`; `crosshatch=false` mempertahankan satu arah utama). |
| `Material.shader(shader)` | Mengevaluasi [shader piksel 2D](shaders.md#2d-pixel-shaders) (`ShaderContext -> Color`) di seluruh permukaan kotak, dan diperbarui secara langsung saat argumen `sig` yang terikat berubah. |

### Kertas, kulit telur, dan arsiran

Hasil akhir permukaan tetap menempel pada `Box`-nya saat bergeser atau berputar:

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

## Efek piksel GPU

Berikan hingga delapan nilai `Effect` dalam `effects=[...]` pada [`Image`](../elements/media.md),
[`Video`](../elements/media.md#video), `Box` ber-`Material`, atau seluruh lapisan
[`Scene3D`](../elements/scenes.md#3d-scenes-and-geometry). Efek dijalankan sesuai
urutan daftar di GPU dan menerima sinyal langsung:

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

| Efek | Parameter |
| --- | --- |
| `Effect.color_correction(...)` | `exposure` (stop, bawaan `0`), `gamma` (`1`), `temperature`, `tint`, `brightness`, `contrast`, `hue` (`Angle`, `0deg`), `saturation` (`1`), `value` (`1`). |
| `Effect.invert(amount=1)` | Memadukan ke arah kanal RGB terbalik (`0..1`). |
| `Effect.posterize(levels=6)` | Mengkuantisasi kanal warna ke dalam pita-pita diskret. |
| `Effect.duotone(shadow, highlight)` | Memetakan luminans di antara dua titik ujung `Color`. |
| `Effect.threshold(threshold=0.5, low, high)` | Memisahkan piksel pada ambang luminans menjadi warna `low` dan `high`. |
| `Effect.channel_mixer(red, green, blue)` | Memetakan ulang kanal keluaran RGB dari daftar bobot 3 elemen `[r, g, b]`. |
