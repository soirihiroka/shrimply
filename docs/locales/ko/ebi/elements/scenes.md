# 2D 및 3D 씬

`Scene2D`와 `Scene3D`는 애니메이션 가능한 카메라를 통해 요소나 3D 객체를 프레이밍하며, 똑바로 선 2D 콜아웃이 월드 공간의 점을 추적할 수 있도록 대응하는 투영 헬퍼를 제공합니다.

| 차원 | 컨테이너 | 카메라 | 월드 ↔ 화면 투영 |
| --- | --- | --- | --- |
| **2D** | `Scene2D(camera=...)` | `Camera2D(target=[0pt, 0pt], zoom=1, rotation=0deg)` | `project2d(point, camera)` 및 `unproject2d(pos, camera)` |
| **3D** | `Scene3D(camera=..., depth=1)` (별칭 `Plot3D`) | `Camera3D(azimuth, elevation, roll, target, zoom, perspective, focal_distance)` | `project3d(point, camera, depth=depth)` |

두 컨테이너 모두 크기를 지정하고 클리핑(`overflow="hidden"`)하며 [`Box`](../layout.md) 안에 배치할 수 있는 일반 `Element`입니다. 카메라 회전과 확대/축소로 인해 타이포그래피가 왜곡되지 않도록 고정 HUD 오버레이와 똑바로 선 레이블은 씬 컨테이너 바깥에 두세요.

## 2D 씬과 카메라

```ebi-scene
../scenes/camera.ebi
```

- `Camera2D(target=[x, y], zoom=1, rotation=0deg)`는 `Scene2D` 뷰포트 중앙에 `target`을 맞춥니다. `zoom`은 양수여야 하며, 양수 `rotation`은 카메라를 시계 방향으로 회전시킵니다(보이는 콘텐츠는 반시계 방향으로 회전합니다).
- `project2d(point, camera)`는 2D 월드 점을 뷰 중앙 기준의 화면 좌표로 매핑하고(위의 *Finish* 같은 똑바로 선 레이블용), `unproject2d(position, camera)`는 역방향으로 매핑합니다. 둘 다 반응형 `sig` 값을 받습니다.
- `Scene2D` 안팎에서 한 2D 요소가 다른 요소의 레이아웃 경계를 직접 따라가야 할 때는 [`Attach(...)`](../layout.md#attachments-and-layout-queries)를 사용하세요.

## 3D 씬과 지오메트리

3D 입체 도형, 메시, [3D 플롯](../charts/3d-plots.md)을 하나의 `Scene3D` 안에 배치하면 라이브 카메라와 WebGPU 깊이 버퍼를 공유합니다.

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

`Transform3D(object, scale=..., rotation=[rx, ry, rz], translation=[x, y, z])`는 균일 크기 조절, XYZ 회전, 평행 이동을 이 순서대로 적용하며, 모든 입력은 시그널을 받을 수 있습니다.

### 입체 도형, 프리미티브 및 메시

| 생성자 | 지오메트리 |
| --- | --- |
| `Cube(size)`, `Prism([width, length, height])` | 상자 모양의 입체 도형. |
| `Sphere`, `Torus`, `Cylinder`, `Cone` | `radius`와 `samples`를 설정할 수 있는 곡면 입체 도형(`Sphere`, `Torus`, `Dot3D`에서 `smooth=true`를 지정하면 표면 법선을 보간합니다). |
| `Line3D(start, end)`, `Dot3D(point)`, `Arrow3D(start, end)` | 원통형 선분, 구형 점 마커 및 화면을 향하는 촉을 가진 깊이 테스트 화살표. |
| `Mesh3D(points, triangles, normals=...)` | 인덱스 삼각형 메시(길이 단위의 `[x, y, z]` 점, 0 기반 인덱스 삼중쌍, 선택적 정점별 `normals` 및 선택적 [GPU 메시 셰이더](../graphics/shaders.md#3d-mesh-shaders)). |
| `SurfaceGrid(points, columns)` | 고정 열 수를 가진 행 우선 점들로부터 구성된 라이브 정점 곡면. |
| `Path3D`, `Scatter3D`, `Wireframe` | 화면 너비 기준 3D 폴리라인, 포인트 클라우드 및 메시 모서리. |

입체 도형과 메시는 기본적으로 조명이 적용됩니다. 조명이 없는 단색 표현을 원하면 `lit=false`를 전달하고, 투명 효과를 원하면 반투명한 `Color`를 사용하세요.

### 3D 플롯, 레이블 및 셰이더 결합하기

- `ThreeDAxes` 객체(`ax.frame()`, `ax.plot_surface(f)`, `ax.plot_parametric_curve(f)`)는 `Scene3D` 안에 직접 마운트되며, `ax.c2p([x, y, z])`는 데이터 좌표를 월드 길이로 변환합니다. [3D 플롯과 필드](../charts/3d-plots.md)를 참고하세요.
- `Scene3D` 바깥에서 레이블의 `position`을 `project3d(world_point, camera, depth=depth)`에 바인딩하면 화면에 평평하게 유지되면서 3D 점을 추적할 수 있습니다.
- [GPU 셰이더](../graphics/shaders.md#3d-mesh-shaders)를 참고하세요.
