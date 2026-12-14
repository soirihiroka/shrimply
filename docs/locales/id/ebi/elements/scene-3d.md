# Scene3D

Tempatkan objek 3D di dalam `Scene3D` untuk memberinya kamera dan *depth buffer* bersama. Posisikan lapisan yang dihasilkan di kanvas dengan kontrol tata letak dan animasi yang sama seperti Box.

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

`Transform3D` menerapkan skala seragam, rotasi x/y/z, lalu translasi. Gunakan sinyal untuk input transformasi apa pun. Kamera menerima `azimuth`, `elevation`, `roll`, `target`, `zoom`, dan `focal_distance`. Aktifkan `perspective` untuk proyeksi perspektif.

## Geometri

| Gunakan | Untuk membangun |
| --- | --- |
| `Cube(size)`, `Prism([width, length, height])` | Benda padat berbentuk kotak. |
| `Sphere`, `Torus`, `Cylinder`, `Cone` | Benda padat bulat dengan jari-jari dan resolusi pengambilan sampel yang dapat dikonfigurasi. |
| `Line3D(start, end)`, `Dot3D(point)` | Segmen silinder atau penanda bulat pada titik dunia. |
| `Arrow3D(start, end)` | Panah yang diuji kedalaman (*depth-tested*) dengan kepala menghadap layar. |
| `Mesh3D(points, triangles)` | Mesh dengan indeks segitiga berbasis nol. Setiap titik adalah `[x, y, z]` dalam satuan panjang. |
| `SurfaceGrid(points, columns)` | Permukaan dari baris-baris titik, dengan jumlah kolom tetap. |
| `Path3D`, `Scatter3D`, `Wireframe` | Jalur selebar layar, penanda, dan tepi mesh. |

Benda padat dan mesh terindeks diberi bayangan secara bawaan. Gunakan `smooth=true` pada `Sphere`, `Torus`, atau `Dot3D` untuk menginterpolasi pencahayaan di seluruh permukaan. `Mesh3D` dapat menyediakan satu arah di `normals` untuk setiap verteks. Demo memusatkan bola berbayangan halus di bukaan torus berbayangan datar. Kubus juga berbayangan datar. Teruskan `lit=false` untuk mempertahankan warna isi yang ditentukan. Gunakan warna dengan alfa untuk translusensi. WebGPU menyelesaikan visibilitas buram per sampel dan mengomposisikan geometri translusen menggunakan pencampuran berbobot.

## Menempatkan plot dan anotasi dalam adegan

`ThreeDAxes.frame()`, `ax.plot_surface(f)`, dan `ax.plot_parametric_curve(f)` menghasilkan objek untuk `Scene3D` yang sama. Gunakan `ax.c2p([x, y, z])` untuk menempatkan benda padat pada koordinat data. Lihat [plot 3D](charts/3d-plots.md) untuk transisi kamera, permukaan, garis arus, dan medan vektor.

Untuk membuat label tegak mengikuti titik dalam adegan, gunakan `project3d(point, camera, depth=depth)` untuk posisi 2D-nya. Tempatkan label langsung di kanvas agar posisinya tetap tidak bergantung pada kamera.

## Shader mesh

Atur `opaque = true` pada `Mesh3D` yang shader fragmen atau isiannya selalu menghasilkan
warna buram sepenuhnya sehingga WebGPU dapat melewati tahap transparansinya.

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

### Lautan beranimasi

GPU menghasilkan tiga level mesh dengan lebar masing-masing 289, 145, dan 73 verteks.
Segitiga menghubungkan level yang berdekatan di sepanjang tepi bersamanya. Pita gelombang memudar
saat panjang gelombangnya mendekati jarak mesh atau piksel lokal.
Alunan panjang yang lembut mendasari dua pita skala menengah yang lebih kuat
dan lapisan riak geometris yang lebih halus. Alunan panjang dan gelombang primer
menggunakan derau Perlin yang ditingkatkan, diikuti oleh derau simpleks untuk
gelombang sekunder dan riak. Lengkungan simpleks memvariasikan jarak dan arah puncak
gelombang. *Vertex shader* menggeser mesh dan menghitung hamburan bawah permukaan (*subsurface scattering*)
untuk puncak yang diterangi dari belakang. *Fragment shader* menggunakan medan gelombang yang sama
untuk normal permukaan, menambahkan buih putih terpecah di puncak tinggi, dan menggunakan
`FragmentContext.pixel_size` untuk menyaring delapan oktav riak simpleks.
Langit dan pantulan Fresnel mengambil sampel panorama HDR yang dimuat jarak jauh yang sama.

```ebi-scene
../scenes/mesh_shaders.ebi
```

[Sumber adegan](../scenes/mesh_shaders.ebi) ·
[HDRI Kloppenheim 06 (Pure Sky), CC0](https://polyhaven.com/a/kloppenheim_06_puresky) ·
[Crest](https://github.com/ivdstudios/crest-oceanrender) ·
[Oktav derau Blender](https://docs.blender.org/manual/en/5.3/render/shader_nodes/textures/noise.html)
