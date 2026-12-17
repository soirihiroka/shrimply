# 셰이더

2D 텍스처, 박스 재질 및 프로그래밍 가능한 3D 메시용 WebGPU 셰이더로 컴파일되는
타입이 지정된 Ebi 함수를 작성하고, [부분 적용](../functions.md#partial-application)을 사용해
상수와 실시간 `sig` 유니폼을 이름으로 바인딩하세요.

## 2D 픽셀 셰이더

`ctx: ShaderContext`를 받아 `Color`를 반환하는 모든 순수 함수 또는 `<sig>` Ebi 함수는
`ShaderTexture(shader=...)` 또는
[`Material.shader(shader=...)`](materials-and-effects.md#surface-materials)를 구동할 수 있습니다:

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

### `ShaderContext`와 셰이더 하위 집합

- `ctx.u`, `ctx.v`, `ctx.uv`는 왼쪽 상단 모서리 기준 `0..1` 정규화 좌표입니다.
  `ctx.resolution`은 픽셀 단위의 `[width, height]`, `ctx.aspect`는 `width / height`,
  `ctx.dpi`는 뷰포트 DPI입니다.
- `ShaderTexture(shader=...)`에서 `size`를 생략하면 표시하는 [`Image`](../elements/media.md)의
  픽셀 크기에 자동으로 맞춰지며, `size=[w, h]`를 전달하면 고정 크기의
  [`Texture`](textures.md)를 구워냅니다.
- 단위 없는 `Number`, `Bool`, `Color` 및 고정 크기 숫자 `List`.
  바인딩된 `sig` 인자는 매 프레임 다시 샘플링됩니다.
- 산술 연산, 비교, `let`, `if`, `return`, 상수 리스트 인덱싱, `Rgb`, 리터럴 `Color`,
  `.to_rgb()` 채널 읽기, 공용 수학 함수 및 순수 보조 함수 호출(GPU에서 32비트 부동소수점으로 평가).
- `shader_wgsl(shader=ripple_shader)`는 GPU 패스를 실행하지 않고 컴파일된 WGSL
  컴퓨트 셰이더 소스 문자열을 반환합니다.

## CPU 및 GPU 공용 수학과 노이즈

일반 Ebi 표현식과 GPU 셰이더는 스칼라 연산(`fract`, `lerp`, `smoothstep`, `clamp`, 삼각함수),
2~4개 요소 숫자 리스트의 벡터 연산(`dot`, `norm`, `normalize` 및 3요소 `cross`, 영벡터 정규화 시 0 반환),
그리고 해석적 도함수를 포함한 2D 그라데이션 노이즈를 공유합니다:

| 함수 | 반환값 | 격자 및 보간 |
| --- | --- | --- |
| `perlin_noise([x, y])` | `[value, dx, dy]` | 정사각형 격자에서 5차 보간을 사용하는 개선된 Perlin 노이즈. |
| `simplex_noise([x, y])` | `[value, dx, dy]` | 삼각형 격자에서 방사형 감쇠를 사용하는 Simplex 그라데이션 노이즈. |

## 3D 메시 셰이더

[`Mesh3D`](../elements/scenes.md#3d-scenes-and-geometry)는 기존 메시를 변위·셰이딩하거나
GPU에서 정점과 삼각형을 절차적으로 생성할 수 있는 네 가지 선택적 GPU 단계를 지원합니다.
프래그먼트 출력이 항상 완전히 불투명하다면 `opaque=true`를 설정해 투명도 패스를 건너뛰세요.

| `Mesh3D` 매개변수 | 컨텍스트 매개변수 | 반환 타입 | 용도 |
| --- | --- | --- | --- |
| `vertex` | `ctx: VertexContext` (`{position: List<Length, 3>, normal: List<Number, 3>}`) | `List<Length, 3>` 또는 `{position: List<Length, 3>, varying: V}` | 오브젝트 공간 정점을 변위시키고 선택적으로 최대 8개의 보간된 varying 성분을 출력합니다. |
| `fragment` | `ctx: FragmentContext` (`{position, normal, front_facing: Bool, pixel_size: Length}`) 및 선택적 `varying: V` | `Color` | 각 프래그먼트를 셰이딩합니다. 최대 4개의 [`Texture`](textures.md) 인자를 바인딩하고 `tex.sample(uv, repeat_x=...)`를 호출할 수 있습니다. |
| `generate_vertex` (`vertex_count`와 함께) | `ctx: MeshIndex` (`{index, vertex_count, triangle_count}`) | `MeshVertex` (`{position: List<Length, 3>, normal: List<Number, 3>}`) | CPU 정점 리스트를 업로드하지 않고 GPU에서 메시 정점을 절차적으로 생성합니다. |
| `generate_triangle` (`triangle_count`와 함께) | `ctx: MeshIndex` (`{index, vertex_count, triangle_count}`) | `List<Number, 3>` | GPU에서 0 기반 `[i0, i1, i2]` 정점 인덱스 삼중항을 출력합니다. |

### 정점 및 프래그먼트 변형

```ebi-scene
../scenes/mesh_ball.ebi
```

### 절차적 GPU 메시 생성 (바다)

`generate_vertex`와 `generate_triangle`로 GPU에서 생성된 절차적 바다 메시:

```ebi-scene
../scenes/mesh_shaders.ebi
```

[장면 소스](../scenes/mesh_shaders.ebi) ·
[Kloppenheim 06 (Pure Sky) HDRI, CC0](https://polyhaven.com/a/kloppenheim_06_puresky) ·
[Crest](https://github.com/ivdstudios/crest-oceanrender) ·
[Blender 노이즈 옥타브](https://docs.blender.org/manual/en/5.3/render/shader_nodes/textures/noise.html)
