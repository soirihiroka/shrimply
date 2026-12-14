# 함수

함수에 타입이 지정된 매개변수와 반환 타입을 지정한 다음, 이름 또는
[XML 태그 구문](syntax.md#xml-tag-syntax)으로 호출할 수 있습니다.

```ebi-demo
fn double(value: Number): Number { return value * 2 }
double(21)
```

제네릭 함수는 타입 매개변수 기본값(`<T = Data>`)과 제약 조건(`<T: Numeric>`)을
지원합니다. 타입 인자는 선언 순서대로 전달하거나 `choose<Right = String>(...)`처럼
이름을 지정해 전달할 수 있습니다. 위치 인자는 이름 지정 인자보다 앞에 와야 합니다.
생략한 타입 인자는 추론되거나 선언된 기본값을 사용합니다. 제네릭 타입 별칭에서도
이름 지정 인자를 사용할 수 있습니다.

## 순수 함수와 권한

함수는 기본적으로 순수 함수입니다. 인자, 불변인 외부 `let` 값, 순수 헬퍼를
읽을 수 있으며 지역 임시 변수는 변경할 수 있습니다. 외부 상태를 읽거나 쓰거나,
실시간 시그널을 받거나, 외부 읽기를 수행하려면 선언부에 명시적인 권한을
지정해야 합니다.

```ebi
let offset = 2
fn double(value: Number): Number { return value * 2 + offset }

mut count = 0
fn<ref> current_count(): Number { return count }
fn<mut, ref> increment(): Unit { count = count + 1 }
fn introduction(): Animation { return wait(2s) }
```

- `mut`는 가변 매개변수와 외부에서 관찰 가능한 쓰기를 허용합니다.
- `sig`는 실시간 시그널 매개변수와 시그널 반환을 허용합니다.
- `ref`는 외부의 가변/시그널 상태 또는 외부 리소스를 읽는 것을 허용합니다.

권한은 함수 타입의 일부이며(`fn (value: Number): Number` 또는
`fn<ref> (): Number` 등), 호출자는 피호출 함수가 요구하는 모든 권한을
허용해야 합니다. 불리언 `assert(condition, message=...)`와 읽기 전용 데이터
쿼리는 순수합니다.

## 시그널 매개변수와 반환

일반 매개변수는 호출 시점의 현재 값을 샘플링합니다. 값을 실시간으로 유지하려면
매개변수와 반환 타입에 `sig`를 표시하고 함수에 `<sig>` 권한을 부여하세요:

```ebi
fn<sig> twice(sig value: Number): sig Number {
    return value * 2
}

mut count = 1
sig doubled = twice(count)
let saved = doubled
count = 2
assert(doubled == 4)
assert(saved == 2)
```

`sig` 매개변수는 상수도 받을 수 있습니다. 실시간 리스트를 반환하려면
`: sig List<Number>`와 같이 작성하세요.

## 익명 함수

익명 함수도 동일한 타입 지정 매개변수 및 반환 구문을 사용하며 렉시컬
바인딩을 캡처합니다:

```ebi-demo
let double = fn (value: Number): Number { return value * 2 }
let answers = [1, 2, 3].map(fn (value: Number): Number {
    return double(value)
})
answers
```

## 부분 적용

단일 절 함수에 하나 이상의 이름 지정 인자를 전달하면서 필수 인자를 최소 하나
이상 비워 두면 나머지 매개변수에 대한 새 함수를 만들 수 있습니다. Ebi는
바인딩된 인자의 타입을 즉시 검사합니다. 모든 필수 인자가 제공되면 Ebi는
함수를 호출하고 생략된 선택적 매개변수에는 기본값을 채웁니다.

```ebi-demo
fn shift(value: Number, offset: Number): Number {
    return value + offset
}

let plus_two = shift(offset = 2)
let operations = { shift = plus_two }
let values = [1, 2, 3].map(operations.shift)
values
```

일반 바인딩 인자는 부분 함수가 생성될 때 샘플링되는 반면, 바인딩된 `sig`
매개변수는 실시간으로 유지됩니다. 부분 함수는 인자로 전달하거나, 반환하거나,
레코드나 리스트에 저장하거나, [GPU 함수](#gpu-functions)에 전달할 수
있습니다.

## 가드가 있는 함수 절

함수는 문자열 리터럴이나 숫자 정제(refinement) 조건으로 선택되는 서로 겹치지
않는 여러 절을 선언할 수 있습니다:

```ebi-demo
fn delay(time: "1s"): Duration { return 1s }
fn delay(time: "2s"): Duration { return 2s }

fn repetitions(count: Int < 1): Duration { return 0s }
fn repetitions(count: Int >= 1): Duration { return count * 1s }

delay("1s") + repetitions(3)
```

`Int`는 `Number`의 정수 정제 타입입니다. 비교 연산에는 일치하는 단위가
필요합니다(예: `Duration <= 1s`). 절의 정의역은 서로 겹치지 않음이 증명
가능해야 하며, 겹치는 절은 소스 순서로 해결되지 않고 컴파일 오류로 처리됩니다.

## 함수 문서화

함수 선언 바로 위에 연속된 `#` 또는 `##` 주석 줄을 작성해 함수를 문서화할 수
있습니다. 언어 서버는 호버, 자동 완성, 시그니처 도움말에서 Markdown 요약을
렌더링합니다. 매개변수에는 `@param`, 반환값에는 `@returns`, 예제에는
`@example`을 사용하세요:

```ebi
## Offset a position by the scene margin.
## @param position - The original horizontal position.
## @returns The position with the margin added.
fn inset(position: Length): Length { return position + 8pt }
```

각 오버로드 절을 설명하려면 각 절 위에 별도의 문서 주석을 작성하세요.

## GPU 함수

`ctx: ShaderContext`를 받고 `Color`를 반환하는 Ebi 함수는 `ShaderTexture` 또는
`Material.shader`를 통해 텍셀 단위로 GPU에서 실행할 수 있습니다.
[부분 적용](#partial-application)을 사용해 유니폼과 실시간 `sig` 매개변수를
이름으로 바인딩하세요:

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
let ripple_shader = rings(phase = phase, shadow = Color("dark4"), tint = Color("blue1"))
let plasma_shader = plasma(phase = phase)

<Box w-full h-full p-14 gap-10 flex-row fill="#11141D">
    <Box flex-1 h-full p-8 rounded-lg fill="#202638">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader = ripple_shader)}/>
    </Box>
    <Box flex-1 h-full p-8 rounded-lg fill="#302331">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader = plasma_shader)}/>
    </Box>
</Box>
animate(progress, to = 1, duration = 6s, ease = "linear")
```

### `ShaderContext`와 지원되는 하위 집합

- `ctx.u`, `ctx.v`, `ctx.uv`는 왼쪽 상단 기준의 정규화된 좌표를 제공합니다.
- `ctx.resolution`은 픽셀 단위의 텍스처 크기를, `ctx.aspect`는 너비를 높이로
  나눈 값을, `ctx.dpi`는 뷰포트 DPI를 제공합니다.
- 바인딩된 인자는 타입 검사가 유지되며, 바인딩된 `sig` 매개변수는 매 프레임
  샘플링되어 GPU 텍스처를 자동으로 업데이트합니다.
- `ShaderTexture`에서 `size`를 생략하면 `Image` 프레임의 픽셀 크기와 일치하며,
  고정 해상도 [텍스처](types/textures.md)를 원하면 `size`를 전달하세요.
- 지원되는 바인딩 입력 타입: 단위가 없는 `Number`, `Bool`, `Color`, 고정 크기
  숫자 리스트.
- 지원되는 본문 구문: 산술 연산, 비교 연산, `let`, `if`, `return`, 상수 리스트
  인덱싱, `Rgb`, 리터럴 `Color`, RGB 채널 읽기, 지원되는 수학 함수, 순수
  헬퍼의 직접 호출. GPU 평가는 32비트 부동소수점을 사용하므로 정규화된
  유한한 색상 채널 값을 반환하세요.

### CPU 및 GPU에서의 수학 연산

일반 Ebi 코드와 텍스처, 머티리얼, 버텍스, 프래그먼트 셰이더는 스칼라 및
벡터 연산을 공유합니다. 스칼라 연산에는 `fract`, `lerp`, `smoothstep`,
`clamp` 및 삼각 함수가 포함됩니다. 벡터 연산에는 `dot`, `norm`, `normalize`,
`cross`가 포함됩니다. 셰이더 벡터에는 2~4개의 숫자로 구성된 고정 길이
리스트를, `cross`에는 3개의 숫자로 구성된 고정 길이 리스트를 사용하세요.
영벡터를 정규화하면 0이 반환됩니다.

두 그래디언트 노이즈 함수는 모두 두 개의 요소를 가진 `List<Number, 2>`를 받아
`[value, dx, dy]`를 반환하며, 여기서 `dx`와 `dy`는 입력 좌표에 대한 해석적
편미분입니다. 일반 Ebi 코드와 메시 버텍스 및 프래그먼트 셰이더에서 사용할 수
있습니다.

| 함수 | 격자 및 보간 |
| --- | --- |
| `perlin_noise([x, y])` | 사각 격자에서 5차(quintic) 보간을 사용하는 개선된 펄린 노이즈입니다. |
| `simplex_noise([x, y])` | 삼각 격자에서 방사형 감쇠(radial falloff)를 사용하는 심플렉스 그래디언트 노이즈입니다. |

### WGSL 내보내기

`shader_wgsl(shader = ripple_shader)`는 GPU 패스를 실행하지 않고 생성된 WGSL
컴퓨트 소스를 반환합니다. WebGPU 호스트는 그룹 0 바인딩 0에 RGBA8 스토리지
텍스처를 바인딩하고 8×8 워크그룹으로 디스패치합니다. 바인딩 1은 읽기 전용
패킹된 32비트 부동소수점 버퍼로, DPI로 시작한 다음 생성된 소스에 명시된
오프셋에 바인딩된 인자들이 이어집니다(`Bool`은 0/1을, `Color`는
직선(straight) sRGBA 채널을 사용합니다).
