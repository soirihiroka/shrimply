# Scene3D

3D 객체를 `Scene3D` 안에 배치하면 공유 카메라와 깊이 버퍼가 적용됩니다. 생성된 레이어는 Box와 동일한 레이아웃 및 애니메이션 제어 기능으로 캔버스에 배치하세요.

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

`Transform3D`는 균일 배율(scale), x/y/z 회전, 이동(translation) 순서로 변환을 적용합니다. 모든 변환 입력에 시그널을 사용할 수 있습니다. 카메라는 `azimuth`, `elevation`, `roll`, `target`, `zoom`, `focal_distance`를 지원합니다. 원근 투영을 사용하려면 `perspective`를 활성화하세요.

## 지오메트리

| 사용 | 생성 대상 |
| --- | --- |
| `Cube(size)`, `Prism([width, length, height])` | 상자 형태의 입체를 만듭니다. |
| `Sphere`, `Torus`, `Cylinder`, `Cone` | 반지름과 샘플링 해상도를 설정할 수 있는 둥근 입체를 만듭니다. |
| `Line3D(start, end)`, `Dot3D(point)` | 원기둥 선분이나 월드 좌표 지점의 구체 마커를 만듭니다. |
| `Arrow3D(start, end)` | 깊이 테스트가 적용되며 머리가 화면을 향하는 화살표를 만듭니다. |
| `Mesh3D(points, triangles)` | 0부터 시작하는 삼각형 인덱스를 사용하는 메시를 만듭니다. 각 점은 길이 단위의 `[x, y, z]`입니다. |
| `SurfaceGrid(points, columns)` | 고정된 열 수를 가진 점들의 행으로부터 곡면을 만듭니다. |
| `Path3D`, `Scatter3D`, `Wireframe` | 화면 너비 기준의 경로, 마커, 메시 모서리를 만듭니다. |

입체 도형과 인덱스 메시는 기본적으로 셰이딩이 적용됩니다. 표면 전체에 조명을 보간하려면 `Sphere`, `Torus` 또는 `Dot3D`에 `smooth=true`를 사용하세요. `Mesh3D`는 `normals`를 통해 각 정점마다 하나의 법선 방향을 제공할 수 있습니다. 데모에서는 플랫 셰이딩이 적용된 토러스의 가운데 구멍에 스무스 셰이딩이 적용된 구를 배치했습니다. 정육면체 역시 플랫 셰이딩이 적용되어 있습니다. 지정한 채우기 색상을 그대로 유지하려면 `lit=false`를 전달하세요. 반투명 효과를 주려면 알파값이 포함된 색상을 사용하세요. WebGPU는 불투명 지오메트리의 가시성을 샘플별로 계산하고, 반투명 지오메트리는 가중 블렌딩(weighted blending)으로 합성합니다.

## 장면에 플롯과 주석 배치하기

`ThreeDAxes.frame()`, `ax.plot_surface(f)`, `ax.plot_parametric_curve(f)`는 모두 동일한 `Scene3D`용 객체를 생성합니다. 데이터 좌표에 입체 도형을 배치하려면 `ax.c2p([x, y, z])`를 사용하세요. 카메라 전환, 곡면, 유선, 벡터장에 대해서는 [3D 플롯](charts/3d-plots.md)을 참고하세요.

세워진 레이블이 장면 속 특정 지점을 따라다니게 하려면 2D 위치로 `project3d(point, camera, depth=depth)`를 사용하세요. 카메라와 무관하게 위치를 고정하려면 레이블을 캔버스에 직접 배치하세요.

## 메시 셰이더

프래그먼트 셰이더나 채우기가 항상 완전히 불투명한 색상을 출력하는 `Mesh3D`에는 `opaque = true`를 설정하세요. 그러면 WebGPU가 투명도 패스를 건너뛸 수 있습니다.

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

### 움직이는 바다

GPU는 가로세로 각각 289, 145, 73개의 정점으로 구성된 3단계 메시를 생성합니다.
인접한 단계끼리는 공유하는 가장자리를 따라 삼각형으로 연결됩니다. 파동 대역은 파장이 국소 메시 간격이나 픽셀 간격에 가까워질수록 서서히 사라집니다.
완만한 긴 너울 위로 더 강한 두 개의 중간 규모 파동 대역과 더 미세한 기하학적 잔물결(chop) 층이 겹쳐집니다. 긴 너울과 주 파동에는 개선된 Perlin 노이즈를 사용하고, 보조 파동과 잔물결에는 심플렉스(simplex) 노이즈를 사용합니다. 심플렉스 워프(simplex warp)는 마루의 간격과 방향에 변화를 줍니다. 정점 셰이더는 메시를 변위시키고 역광을 받는 파도 마루의 표면하 산란(subsurface scattering)을 계산합니다. 프래그먼트 셰이더는 동일한 파동장을 사용해 표면 법선을 구하고, 높은 마루에 부서지는 흰 물거품을 추가하며, `FragmentContext.pixel_size`를 사용해 8옥타브의 심플렉스 잔물결을 필터링합니다.
하늘과 프레넬(Fresnel) 반사는 원격으로 불러온 동일한 HDR 파노라마를 샘플링합니다.

```ebi-scene
../scenes/mesh_shaders.ebi
```

[장면 소스](../scenes/mesh_shaders.ebi) ·
[Kloppenheim 06 (Pure Sky) HDRI, CC0](https://polyhaven.com/a/kloppenheim_06_puresky) ·
[Crest](https://github.com/ivdstudios/crest-oceanrender) ·
[Blender 노이즈 옥타브](https://docs.blender.org/manual/en/5.3/render/shader_nodes/textures/noise.html)
