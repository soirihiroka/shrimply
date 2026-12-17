# Shader

Tulis fungsi Ebi bertipe yang dikompilasi menjadi shader WebGPU untuk tekstur 2D,
material kotak, dan mesh 3D yang dapat diprogram, menggunakan [aplikasi parsial](../functions.md#partial-application)
untuk mengikat konstanta dan uniform `sig` langsung berdasarkan nama.

## Shader piksel 2D

Setiap fungsi Ebi murni atau `<sig>` yang menerima `ctx: ShaderContext` dan mengembalikan
`Color` dapat menggerakkan `ShaderTexture(shader=...)` atau
[`Material.shader(shader=...)`](materials-and-effects.md#surface-materials):

```ebi-demo-open
fn<sig> rings(ctx: ShaderContext, sig phase: Number, shadow: Color, tint: Color): Color {
    let x = ctx.aspect * (2 * ctx.u - 1) - 0.26 * cos(phase)
    let y = 2 * ctx.v - 1 - 0.26 * sin(phase)
    let distance = hypot(x, y)
    let wave = 0.5 + 0.5 * cos(20 * distance - 3 * phase)
    let glow = wave * wave / (1 + 1.15 * distance * distance)
    return Rgb(
        lerp(shadow.to_rgb().red, tint.to_rgb().red, glow),
        lerp(shadow.to_rgb().green, tint.to_rgb().green, glow),
        lerp(shadow.to_rgb().blue, tint.to_rgb().blue, glow),
    )
}

fn<sig> plasma(ctx: ShaderContext, sig phase: Number): Color {
    let x = ctx.aspect * (2 * ctx.u - 1)
    let y = 2 * ctx.v - 1
    let flow_x = x + 0.38 * sin(2 * y + 0.95 * cos(3 * x + phase))
    let flow_y = y + 0.33 * cos(2.4 * x - 0.95 * sin(3 * y - phase))
    let current = sin(3.8 * flow_x + 2.6 * flow_y + 1.4 * sin(2.7 * flow_y - phase))
    let shear = cos(1.7 * flow_x - 4.6 * flow_y + 1.2 * sin(2.1 * flow_x + phase))
    let seam = sin(4.5 * flow_y + 2.4 * flow_x + 1.6 * current)
    let glow = 0.5 + 0.24 * current + 0.18 * shear + 0.08 * seam
    let rim = 1 - abs(seam)
    let hue = TAU * (0.56 + 0.89 * glow - 0.21 * shear)
    let highlight = glow * glow * (0.6 * glow + 0.18 * rim * rim)
    let chroma = 0.5 * glow * (1 - highlight)
    return Rgb(
        highlight + chroma * (1 + cos(hue)),
        highlight + chroma * (1 + cos(hue - TAU / 3)),
        highlight + chroma * (1 + cos(hue + TAU / 3)),
    )
}

mut progress = 0
sig phase = TAU * progress
let ripple_shader = rings(phase=phase, shadow=Color("dark4"), tint=Color("blue1"))
let plasma_shader = plasma(phase=phase)

<Box w-full h-full p-14 gap-10 flex-row fill="#11141D">
    <Box flex-1 h-full p-8 rounded-lg fill="#202638">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader=ripple_shader)}/>
    </Box>
    <Box flex-1 h-full p-8 rounded-lg fill="#302331">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader=plasma_shader)}/>
    </Box>
</Box>
animate(progress, to=1, duration=6s, ease="linear")
```

### `ShaderContext` dan subset shader

- `ctx.u`, `ctx.v`, dan `ctx.uv` adalah koordinat ternormalisasi `0..1`
  dari sudut kiri atas; `ctx.resolution` adalah `[width, height]` dalam
  piksel; `ctx.aspect` adalah `width / height`; `ctx.dpi` adalah DPI viewport.
- Abaikan `size` pada `ShaderTexture(shader=...)` agar otomatis mengikuti ukuran piksel
  [`Image`](../elements/media.md) yang menampilkannya, atau berikan `size=[w, h]`
  untuk menghasilkan [`Texture`](textures.md) berukuran tetap.
- `Number` tanpa satuan, `Bool`, `Color`, dan `List` numerik berukuran tetap.
  Argumen `sig` yang terikat diambil sampelnya ulang di setiap frame.
- Aritmetika, perbandingan, `let`, `if`, `return`, pengindeksan daftar konstan,
  `Rgb`, literal `Color`, pembacaan kanal `.to_rgb()`, fungsi matematika bersama,
  dan pemanggilan fungsi pembantu murni (dievaluasi dalam float 32-bit di GPU).
- `shader_wgsl(shader=ripple_shader)` mengembalikan string kode sumber compute shader
  WGSL yang dikompilasi tanpa menjalankan pass GPU.

## Matematika dan derau bersama CPU dan GPU

Ekspresi Ebi biasa dan shader GPU berbagi operasi skalar (`fract`, `lerp`,
`smoothstep`, `clamp`, trigonometri), operasi vektor pada daftar numerik 2–4 elemen
(`dot`, `norm`, `normalize`, dan `cross` 3 elemen, di mana menormalisasi vektor nol
mengembalikan nol), serta derau gradien 2D dengan turunan analitik:

| Fungsi | Mengembalikan | Kisi dan interpolasi |
| --- | --- | --- |
| `perlin_noise([x, y])` | `[value, dx, dy]` | Derau Perlin yang disempurnakan dengan interpolasi kuintik pada kisi persegi. |
| `simplex_noise([x, y])` | `[value, dx, dy]` | Derau gradien simplex dengan peluruhan radial pada kisi segitiga. |

## Shader mesh 3D

[`Mesh3D`](../elements/scenes.md#3d-scenes-and-geometry) mendukung empat tahap GPU
opsional, baik untuk menggeser dan memberi bayangan mesh yang ada maupun menghasilkan
verteks dan segitiga secara prosedural di GPU. Atur `opaque=true` jika keluaran fragmen
selalu buram sepenuhnya untuk melewati pass transparansi.

| Parameter `Mesh3D` | Parameter konteks | Tipe kembalian | Tujuan |
| --- | --- | --- | --- |
| `vertex` | `ctx: VertexContext` (`{position: List<Length, 3>, normal: List<Number, 3>}`) | `List<Length, 3>` atau `{position: List<Length, 3>, varying: V}` | Menggeser verteks dalam ruang objek dan secara opsional mengeluarkan hingga 8 komponen `varying` terinterpolasi. |
| `fragment` | `ctx: FragmentContext` (`{position, normal, front_facing: Bool, pixel_size: Length}`), ditambah `varying: V` opsional | `Color` | Memberi bayangan setiap fragmen; dapat mengikat hingga 4 argumen [`Texture`](textures.md) dan memanggil `tex.sample(uv, repeat_x=...)`. |
| `generate_vertex` (dengan `vertex_count`) | `ctx: MeshIndex` (`{index, vertex_count, triangle_count}`) | `MeshVertex` (`{position: List<Length, 3>, normal: List<Number, 3>}`) | Membangun verteks mesh secara prosedural di GPU tanpa mengunggah daftar verteks dari CPU. |
| `generate_triangle` (dengan `triangle_count`) | `ctx: MeshIndex` (`{index, vertex_count, triangle_count}`) | `List<Number, 3>` | Mengeluarkan tripel indeks verteks berbasis nol `[i0, i1, i2]` di GPU. |

### Deformasi verteks dan fragmen

```ebi-scene
../scenes/mesh_ball.ebi
```

### Pembuatan mesh GPU prosedural (lautan)

Mesh lautan prosedural yang dihasilkan di GPU dengan `generate_vertex` dan `generate_triangle`:

```ebi-scene
../scenes/mesh_shaders.ebi
```

[Sumber adegan](../scenes/mesh_shaders.ebi) ·
[Kloppenheim 06 (Pure Sky) HDRI, CC0](https://polyhaven.com/a/kloppenheim_06_puresky) ·
[Crest](https://github.com/ivdstudios/crest-oceanrender) ·
[Oktaf derau Blender](https://docs.blender.org/manual/en/5.3/render/shader_nodes/textures/noise.html)
