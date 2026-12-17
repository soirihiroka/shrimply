# Shader'lar

2D dokular, kutu malzemeleri ve programlanabilir 3D ağlar (mesh) için WebGPU shader'larına
derlenen tipli Ebi fonksiyonları yazın; sabitleri ve canlı `sig` uniform'larını adıyla bağlamak
için [kısmi uygulama](../functions.md#partial-application) kullanın.

## 2D piksel shader'ları

`ctx: ShaderContext` alan ve bir `Color` döndüren herhangi bir saf veya `<sig>` Ebi fonksiyonu
`ShaderTexture(shader=...)` veya
[`Material.shader(shader=...)`](materials-and-effects.md#surface-materials) için kullanılabilir:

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

### `ShaderContext` ve shader alt kümesi

- `ctx.u`, `ctx.v` ve `ctx.uv`, sol üst köşeden `0..1` aralığında normalleştirilmiş
  koordinatlardır; `ctx.resolution` piksel cinsinden `[width, height]`; `ctx.aspect`
  `width / height`; `ctx.dpi` ise görünüm alanı DPI değeridir.
- Görüntüleyen [`Image`](../elements/media.md) öğesinin piksel boyutuna otomatik olarak
  uyması için `ShaderTexture(shader=...)` üzerinde `size` parametresini atlayın veya sabit
  boyutlu bir [`Texture`](textures.md) üretmek için `size=[w, h]` verin.
- Birimsiz `Number`, `Bool`, `Color` ve sabit boyutlu sayısal `List` türleri.
  Bağlı `sig` argümanları her karede yeniden örneklenir.
- Aritmetik, karşılaştırmalar, `let`, `if`, `return`, sabit indeksli liste erişimi,
  `Rgb`, sabit `Color`, `.to_rgb()` kanal okumaları, paylaşılan matematik fonksiyonları
  ve saf yardımcı fonksiyon çağrıları (GPU üzerinde 32 bit kayan noktalı sayı olarak değerlendirilir).
- `shader_wgsl(shader=ripple_shader)`, bir GPU geçişi çalıştırmadan derlenmiş
  WGSL compute shader kaynak kodunu metin olarak döndürür.

## Ortak CPU ve GPU matematiği ve gürültüsü

Normal Ebi ifadeleri ve GPU shader'ları skaler işlemleri (`fract`, `lerp`, `smoothstep`,
`clamp`, trigonometri), 2–4 elemanlı sayısal listeler üzerindeki vektör işlemlerini (`dot`,
`norm`, `normalize` ve 3 elemanlı `cross`; sıfır vektörünü normalleştirmek sıfır döndürür)
ve analitik türevli 2D gradyan gürültüsünü paylaşır:

| Fonksiyon | Döndürdüğü değer | Kafes ve enterpolasyon |
| --- | --- | --- |
| `perlin_noise([x, y])` | `[value, dx, dy]` | Kare kafes üzerinde beşinci derece enterpolasyonlu geliştirilmiş Perlin gürültüsü. |
| `simplex_noise([x, y])` | `[value, dx, dy]` | Üçgen kafes üzerinde radyal azalmalı Simplex gradyan gürültüsü. |

## 3D mesh shader'ları

[`Mesh3D`](../elements/scenes.md#3d-scenes-and-geometry), mevcut bir ağı yerinden oynatıp
gölgelendirmek ya da GPU üzerinde prosedürel olarak tepe noktaları ve üçgenler üretmek için
dört isteğe bağlı GPU aşamasını destekler. Parçacık (fragment) çıktısı her zaman tamamen opaksa
saydamlık geçişini atlamak için `opaque=true` ayarlayın.

| `Mesh3D` parametresi | Bağlam parametresi | Dönüş tipi | Amaç |
| --- | --- | --- | --- |
| `vertex` | `ctx: VertexContext` (`{position: List<Length, 3>, normal: List<Number, 3>}`) | `List<Length, 3>` veya `{position: List<Length, 3>, varying: V}` | Nesne uzayındaki tepe noktalarını yerinden oynatır ve isteğe bağlı olarak 8'e kadar enterpolasyonlu `varying` bileşeni üretir. |
| `fragment` | `ctx: FragmentContext` (`{position, normal, front_facing: Bool, pixel_size: Length}`) ve isteğe bağlı `varying: V` | `Color` | Her parçacığı gölgelendirir; en fazla 4 [`Texture`](textures.md) argümanı bağlayabilir ve `tex.sample(uv, repeat_x=...)` çağırabilir. |
| `generate_vertex` (`vertex_count` ile) | `ctx: MeshIndex` (`{index, vertex_count, triangle_count}`) | `MeshVertex` (`{position: List<Length, 3>, normal: List<Number, 3>}`) | CPU tepe noktası listeleri yüklemeden GPU üzerinde prosedürel olarak ağ tepe noktaları oluşturur. |
| `generate_triangle` (`triangle_count` ile) | `ctx: MeshIndex` (`{index, vertex_count, triangle_count}`) | `List<Number, 3>` | GPU üzerinde sıfır tabanlı `[i0, i1, i2]` tepe noktası indeks üçlüleri üretir. |

### Tepe noktası ve parçacık deformasyonu

```ebi-scene
../scenes/mesh_ball.ebi
```

### Prosedürel GPU ağ üretimi (okyanus)

`generate_vertex` ve `generate_triangle` ile GPU üzerinde üretilen prosedürel okyanus ağı:

```ebi-scene
../scenes/mesh_shaders.ebi
```

[Sahne kaynağı](../scenes/mesh_shaders.ebi) ·
[Kloppenheim 06 (Pure Sky) HDRI, CC0](https://polyhaven.com/a/kloppenheim_06_puresky) ·
[Crest](https://github.com/ivdstudios/crest-oceanrender) ·
[Blender gürültü oktavları](https://docs.blender.org/manual/en/5.3/render/shader_nodes/textures/noise.html)
