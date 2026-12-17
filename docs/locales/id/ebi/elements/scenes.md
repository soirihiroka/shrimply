# Adegan 2D dan 3D

`Scene2D` dan `Scene3D` membingkai elemen atau objek 3D melalui kamera yang dapat dianimasikan, serta menyediakan fungsi proyeksi yang sesuai agar label 2D yang tegak dapat mengikuti titik di ruang dunia.

| Dimensi | Wadah | Kamera | Proyeksi dunia ↔ layar |
| --- | --- | --- | --- |
| **2D** | `Scene2D(camera=...)` | `Camera2D(target=[0pt, 0pt], zoom=1, rotation=0deg)` | `project2d(point, camera)` dan `unproject2d(pos, camera)` |
| **3D** | `Scene3D(camera=..., depth=1)` (alias `Plot3D`) | `Camera3D(azimuth, elevation, roll, target, zoom, perspective, focal_distance)` | `project3d(point, camera, depth=depth)` |

Kedua wadah adalah `Element` biasa yang dapat Anda atur ukurannya, potong (`overflow="hidden"`), dan tempatkan di dalam [`Box`](../layout.md). Letakkan lapisan HUD tetap dan label tegak di luar wadah adegan agar rotasi dan zoom kamera tidak mendistorsi tipografinya.

## Adegan dan kamera 2D

```ebi-scene
../scenes/camera.ebi
```

- `Camera2D(target=[x, y], zoom=1, rotation=0deg)` memusatkan `target` di dalam viewport `Scene2D`. `zoom` harus tetap positif; `rotation` positif memutar kamera searah jarum jam (memutar konten yang terlihat berlawanan arah jarum jam).
- `project2d(point, camera)` memetakan titik dunia 2D ke koordinat layar relatif terhadap pusat tampilan (untuk label tegak seperti *Finish* di atas), dan `unproject2d(position, camera)` memetakan kembali. Keduanya menerima nilai `sig` reaktif.
- Di dalam atau di luar `Scene2D`, gunakan [`Attach(...)`](../layout.md#attachments-and-layout-queries) ketika satu elemen 2D harus mengikuti batas tata letak elemen lain secara langsung.

## Adegan dan geometri 3D

Tempatkan benda pejal 3D, mesh, dan [plot 3D](../charts/3d-plots.md) di dalam satu `Scene3D` agar semuanya berbagi kamera aktif dan buffer kedalaman WebGPU:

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

`Transform3D(object, scale=..., rotation=[rx, ry, rz], translation=[x, y, z])` menerapkan skala seragam, rotasi XYZ, dan translasi secara berurutan; setiap masukan menerima sinyal.

### Benda pejal, primitif, dan mesh

| Konstruktor | Geometri |
| --- | --- |
| `Cube(size)`, `Prism([width, length, height])` | Benda pejal berbentuk kotak. |
| `Sphere`, `Torus`, `Cylinder`, `Cone` | Benda pejal melengkung dengan `radius` dan `samples` yang dapat dikonfigurasi (`smooth=true` pada `Sphere`, `Torus`, atau `Dot3D` menginterpolasi normal permukaan). |
| `Line3D(start, end)`, `Dot3D(point)`, `Arrow3D(start, end)` | Segmen silindris, penanda titik bulat, dan panah beruji kedalaman dengan kepala menghadap layar. |
| `Mesh3D(points, triangles, normals=...)` | Mesh segitiga terindeks (titik `[x, y, z]` dalam satuan panjang, tripel indeks berbasis nol, `normals` per-simpul opsional, dan [shader mesh GPU](../graphics/shaders.md#3d-mesh-shaders) opsional). |
| `SurfaceGrid(points, columns)` | Permukaan bersimpul langsung yang dibangun dari titik berurutan baris dengan jumlah kolom tetap. |
| `Path3D`, `Scatter3D`, `Wireframe` | Poligaris 3D selebar layar, awan titik, dan tepi mesh. |

Benda pejal dan mesh diberi pencahayaan secara bawaan; berikan `lit=false` untuk warna datar tanpa pencahayaan, atau gunakan `Color` tembus cahaya untuk transparansi.

### Menggabungkan plot 3D, label, dan shader

- Objek `ThreeDAxes` (`ax.frame()`, `ax.plot_surface(f)`, `ax.plot_parametric_curve(f)`) dipasang langsung di dalam `Scene3D`, dan `ax.c2p([x, y, z])` mengonversi koordinat data menjadi panjang dunia; lihat [Plot dan Medan 3D](../charts/3d-plots.md).
- Ikat `position` label ke `project3d(world_point, camera, depth=depth)` di luar `Scene3D` agar mengikuti titik 3D sambil tetap datar di layar.
- Lihat [Shader GPU](../graphics/shaders.md#3d-mesh-shaders).
