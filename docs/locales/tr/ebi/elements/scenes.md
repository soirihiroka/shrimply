# 2B ve 3B Sahneler

`Scene2D` ve `Scene3D`, öğeleri veya 3B nesneleri canlandırılabilir bir kamera aracılığıyla çerçeveler ve dik 2B açıklamaların dünya uzayı noktalarını izleyebilmesi için uyumlu projeksiyon yardımcıları sunar.

| Boyut | Kapsayıcı | Kamera | Dünya ↔ ekran projeksiyonu |
| --- | --- | --- | --- |
| **2B** | `Scene2D(camera=...)` | `Camera2D(target=[0pt, 0pt], zoom=1, rotation=0deg)` | `project2d(point, camera)` ve `unproject2d(pos, camera)` |
| **3B** | `Scene3D(camera=..., depth=1)` (takma ad `Plot3D`) | `Camera3D(azimuth, elevation, roll, target, zoom, perspective, focal_distance)` | `project3d(point, camera, depth=depth)` |

Her iki kapsayıcı da boyutlandırabileceğiniz, kırpabileceğiniz (`overflow="hidden"`) ve bir [`Box`](../layout.md) içine yerleştirebileceğiniz normal `Element` öğeleridir. Kamera dönüşü ve yakınlaştırmasının tipografilerini bozmaması için sabit HUD katmanlarını ve dik etiketleri sahne kapsayıcısının dışında tutun.

## 2B sahneler ve kameralar

```ebi-scene
../scenes/camera.ebi
```

- `Camera2D(target=[x, y], zoom=1, rotation=0deg)`, `target` noktasını `Scene2D` görünüm alanında ortalar. `zoom` pozitif kalmalıdır; pozitif `rotation` kamerayı saat yönünde döndürür (görünür içeriği saat yönünün tersine çevirir).
- `project2d(point, camera)`, 2B dünya noktasını görünüm merkezine göre ekran koordinatlarına eşler (yukarıdaki *Finish* gibi dik etiketler için) ve `unproject2d(position, camera)` tersine eşler. Her ikisi de tepkisel `sig` değerlerini kabul eder.
- Bir `Scene2D` içinde veya dışında, bir 2B öğenin başka bir öğenin yerleşim sınırlarını doğrudan izlemesi gerektiğinde [`Attach(...)`](../layout.md#attachments-and-layout-queries) kullanın.

## 3B sahneler ve geometri

Canlı bir kamerayı ve WebGPU derinlik arabelleğini paylaşmaları için 3B katıları, ağları ve [3B grafikleri](../charts/3d-plots.md) tek bir `Scene3D` içine yerleştirin:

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

`Transform3D(object, scale=..., rotation=[rx, ry, rz], translation=[x, y, z])`, bu sırayla tekdüze ölçekleme, XYZ döndürme ve öteleme uygular; her girdi bir sinyal kabul eder.

### Katılar, ilkeller ve ağlar

| Oluşturucu | Geometri |
| --- | --- |
| `Cube(size)`, `Prism([width, length, height])` | Kutu biçimli katılar. |
| `Sphere`, `Torus`, `Cylinder`, `Cone` | Yapılandırılabilir `radius` ve `samples` değerlerine sahip eğri katılar (`Sphere`, `Torus` veya `Dot3D` üzerinde `smooth=true`, yüzey normallerini ara değerler). |
| `Line3D(start, end)`, `Dot3D(point)`, `Arrow3D(start, end)` | Silindirik doğru parçası, küresel nokta işaretçisi ve ekrana bakan uca sahip derinlik testli ok. |
| `Mesh3D(points, triangles, normals=...)` | Dizinli üçgen ağı (uzunluk birimlerinde `[x, y, z]` noktaları, sıfır tabanlı dizin üçlüleri, isteğe bağlı köşe başına `normals` ve isteğe bağlı [GPU ağ gölgelendiricileri](../graphics/shaders.md#3d-mesh-shaders)). |
| `SurfaceGrid(points, columns)` | Sabit sütun sayısıyla satır öncelikli noktalardan oluşturulan canlı köşeli yüzey. |
| `Path3D`, `Scatter3D`, `Wireframe` | Ekran genişliğinde 3B çoklu doğrular, nokta bulutları ve ağ kenarları. |

Katılar ve ağlar varsayılan olarak ışıklandırılır; düz ışıksız renk için `lit=false` verin veya saydamlık için yarı saydam bir `Color` kullanın.

### 3B grafikleri, etiketleri ve gölgelendiricileri birleştirme

- `ThreeDAxes` nesneleri (`ax.frame()`, `ax.plot_surface(f)`, `ax.plot_parametric_curve(f)`) doğrudan `Scene3D` içine yerleştirilir ve `ax.c2p([x, y, z])` veri koordinatlarını dünya uzunluklarına dönüştürür; bkz. [3B Grafikler ve Alanlar](../charts/3d-plots.md).
- Bir etiketin `position` özelliğini `Scene3D` dışında `project3d(world_point, camera, depth=depth)` ile bağlayın; böylece ekranda düz kalırken 3B noktayı izler.
- Bkz. [GPU Gölgelendiricileri](../graphics/shaders.md#3d-mesh-shaders).
