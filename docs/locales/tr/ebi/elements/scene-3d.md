# Scene3D

3B nesnelere ortak bir kamera ve derinlik arabelleği vermek için onları bir `Scene3D` içine yerleştirin. Ortaya çıkan katmanı, bir Box ile aynı düzen ve animasyon denetimleriyle tuvalde konumlandırın.

```ebi-demo-open
let block = Cube(84pt, fill=Color("blue2"))
let ball = Sphere(radius=39pt, samples=28, smooth=true, fill=Color("orange2"))
let ring = Torus(radius=62pt, tube_radius=12pt, samples=28, smooth=false, fill=Color("green3"))
let center = [72pt, 0pt, 0pt]
mut spin = 0deg
mut heading = -75deg
sig camera = Camera3D(azimuth=heading, elevation=22deg, zoom=0.82, perspective=true)
<Scene3D camera={camera}>
    {Transform3D(block, translation=[-101pt, 0pt, 0pt], rotation=[0deg, spin, spin])}
    {Transform3D(ball, translation=center)}
    {Transform3D(ring, translation=center, rotation=[68deg + spin, 0deg, 0deg])}
</Scene3D>
<Animation flow="parallel">
    {animate(spin, to=360deg, duration=6s, ease="linear")}
    <Animation flow="sequence">
        {animate(heading, to=-105deg, duration=3s, ease="smootherstep")}
        {animate(heading, to=-75deg, duration=3s, ease="smootherstep")}
    </Animation>
</Animation>
```

`Transform3D` tekdüze ölçekleme, x/y/z döndürme ve ardından öteleme uygular. Herhangi bir dönüşüm girdisi için bir sinyal kullanın. Kamera `azimuth`, `elevation`, `roll`, `target`, `zoom` ve `focal_distance` değerlerini kabul eder. Perspektif izdüşümü için `perspective` seçeneğini etkinleştirin.

## Geometri

| Kullanım | Oluşturulacak öğe |
| --- | --- |
| `Cube(size)`, `Prism([width, length, height])` | Kutu biçimli katı cisimler. |
| `Sphere`, `Torus`, `Cylinder`, `Cone` | Yapılandırılabilir yarıçap ve örnekleme çözünürlüğüne sahip yuvarlak katı cisimler. |
| `Line3D(start, end)`, `Dot3D(point)` | Bir dünya noktasında silindirik bir parça veya küresel bir işaretçi. |
| `Arrow3D(start, end)` | Ekrana dönük bir uca sahip, derinlik testli bir ok. |
| `Mesh3D(points, triangles)` | Sıfır tabanlı üçgen dizinlerine sahip bir ağ. Her nokta uzunluk cinsinden `[x, y, z]` şeklindedir. |
| `SurfaceGrid(points, columns)` | Sabit sayıda sütunla nokta satırlarından oluşan bir yüzey. |
| `Path3D`, `Scatter3D`, `Wireframe` | Ekran genişliğinde yollar, işaretçiler ve ağ kenarları. |

Katı cisimler ve dizinlenmiş ağlar varsayılan olarak gölgelendirilir. Yüzey boyunca aydınlatmayı enterpole etmek için `Sphere`, `Torus` veya `Dot3D` üzerinde `smooth=true` kullanın. Bir `Mesh3D`, her köşe için `normals` içinde bir yön sağlayabilir. Demo, düz gölgelendirilmiş bir simidin açıklığına yumuşak gölgelendirilmiş bir topu ortalar. Küp de düz gölgelendirilmiştir. Belirtilen dolgu rengini korumak için `lit=false` geçirin. Yarı saydamlık için alfa kanallı bir renk kullanın. WebGPU, örnek başına opak görünürlüğü çözer ve yarı saydam geometriyi ağırlıklı karıştırma kullanarak birleştirir.

## Sahneye grafikler ve açıklamalar yerleştirme

`ThreeDAxes.frame()`, `ax.plot_surface(f)` ve `ax.plot_parametric_curve(f)`, aynı `Scene3D` için nesneler üretir. Katı cisimleri veri koordinatlarına yerleştirmek için `ax.c2p([x, y, z])` kullanın. Kamera geçişleri, yüzeyler, akım çizgileri ve vektör alanları için [3B grafikler](charts/3d-plots.md) sayfasına bakın.

Dik duran bir etiketin sahnedeki bir noktayı takip etmesini sağlamak için 2B konumu olarak `project3d(point, camera, depth=depth)` kullanın. Konumunu kameradan bağımsız tutmak için etiketi doğrudan tuvale yerleştirin.

## Ağ gölgelendiricileri

Parça gölgelendiricisi veya dolgusu her zaman tam opak renk üreten bir `Mesh3D` üzerinde
`opaque = true` ayarlayın; böylece WebGPU saydamlık geçişini atlayabilir.

```ebi-demo-open
fn stretch(ctx: VertexContext): List<Length, 3> {
    let p = ctx.position
    return [p[0], p[1], p[2] * 1.4]
}

fn shade(ctx: FragmentContext): Color {
    let light = 0.25 + 0.75 * max(0, ctx.normal[0] * 0.6 + ctx.normal[2] * 0.8)
    return Rgb(0.3 * light, 0.7 * light, light)
}

let ball = Sphere(radius=54pt, smooth=true)
<Scene3D>
    {Mesh3D(ball.points, ball.triangles, normals=ball.normals, vertex=stretch, fragment=shade)}
</Scene3D>
```

### Canlandırılmış okyanus

GPU, enine 289, 145 ve 73 köşeye sahip üç ağ düzeyi oluşturur.
Üçgenler, komşu düzeyleri ortak kenarları boyunca birbirine bağlar. Dalga bantları,
dalga boyları yerel ağ veya piksel aralığına yaklaştıkça sönümlenir.
Hafif bir uzun kabarma, iki daha güçlü
orta ölçekli bandın ve daha ince bir geometrik çalkantı katmanının altında yer alır. Uzun kabarma ve
birincil dalgalar geliştirilmiş Perlin gürültüsü kullanır; ikincil dalgalar ve
çalkantı için ise simplex gürültüsü izler. Bir simplex bükümü, dalga tepelerinin aralığını ve yönünü
değiştirir. Köşe gölgelendiricisi ağı yerinden oynatır ve arkadan aydınlatmalı dalga tepeleri için
yüzey altı saçılmayı hesaplar. Parça gölgelendiricisi yüzey normali için aynı dalga alanını
kullanır, yüksek tepelere parçalı köpükler ekler ve sekiz oktavlık simplex dalgacıklarını
filtrelemek için `FragmentContext.pixel_size` kullanır.
Gökyüzü ve Fresnel yansımaları, uzaktan yüklenen aynı HDR panoramayı örnekler.

```ebi-scene
../scenes/mesh_shaders.ebi
```

[Sahne kaynağı](../scenes/mesh_shaders.ebi) ·
[Kloppenheim 06 (Pure Sky) HDRI, CC0](https://polyhaven.com/a/kloppenheim_06_puresky) ·
[Crest](https://github.com/ivdstudios/crest-oceanrender) ·
[Blender gürültü oktavları](https://docs.blender.org/manual/en/5.3/render/shader_nodes/textures/noise.html)
