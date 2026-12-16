# 변수

```ebi-demo-open
mut level = 0.25
let track_width = 252pt
sig bar_width = track_width * level
sig diameter = 32pt + 88pt * level
sig angle = 180deg * level

<Box flex-col items-center gap-12 x_align={Align.Center} y_align={Align.Center}>
    <Box width={track_width} h-120>
        <Box absolute width={diameter} height={diameter} rounded-full bg-green3
            position={[-25%, 0%]} x_align={Align.Center} y_align={Align.Center} />
        <Box absolute w-84 h-54 rounded-6 bg-orange2 rotation={angle}
            position={[25%, 0%]} x_align={Align.Center} y_align={Align.Center} />
    </Box>
    <Text font_size={36pt} font_weight={650} fill="light1">{level:.0%}</Text>
    <Box width={track_width} h-8 rounded-full bg-dark3>
        <Box absolute width={bar_width} h-full rounded-full bg-blue3
            x_align={Align.Start} y_align={Align.Center} />
    </Box>
</Box>

animate(level, to=0.9, duration=1.4s, ease="smootherstep")
animate(level, to=0.25, duration=1.4s, ease="smootherstep")
```

목표 레벨을 변경하여 원의 확대/축소, 사각형의 회전, 진행률 미터가 함께
업데이트되는 모습을 확인해 보세요.

## 바인딩 및 반응성

Ebi에는 세 가지 바인딩 형식이 있습니다:

- `let`은 현재 상태의 불변 값 스냅샷을 캡처합니다.
- `mut`는 다시 할당하거나 `animate(...)`로 구동할 수 있는 가변 입력을 생성합니다.
- `sig`는 다른 입력에서 파생되어 해당 입력이 변경될 때마다 자동으로 업데이트되는 반응형 시그널을 정의합니다.

표준 이름은 보호되며, 바깥쪽 스코프의 바인딩을 가리는(shadowing) 것은 오류입니다.

요소 속성은 라이브 표현식을 유지합니다. 라이브 종속성 대신 스냅샷이 필요할 때는
`let saved = level`을 사용하세요. 시그널 표현식은 순수(pure)해야 하며,
두 개의 애니메이션이 동시에 같은 `mut` 입력에 쓸 수 없습니다.

함수에서 라이브 시그널을 전달하고 반환하는 방법은
[시그널 매개변수 및 반환값](functions.md#signal-parameters-and-returns)을 참조하세요.
키프레임 시그널 애니메이션은 [커브](types/curves.md)를 참조하세요.

## 리플렉트 입력

`reflect(default, key=..., label=...)`은 모듈 스코프에 타입이 지정된 런타임 입력을 노출하여
Shrimply 인스펙터, 브라우저 플레이그라운드 또는 [CLI](cli.md#reflected-input-overrides)에서
값을 조정할 수 있게 합니다:

```ebi-demo
let title = reflect("Opening titles")
let accent = reflect(Color("blue3"), key="palette.accent", label="Accent Color")
let max_lines: Option<Number> = reflect(None)
let opacity: Percent<0%, 100%, 5%> = reflect(50%)
let style = { fill=reflect(Color("light1")), radius=reflect(12pt) }
{title=title, colors=[accent, style.fill], max_lines=max_lines, opacity=opacity, style=style}
```

위에서 제목, 강조 색상 또는 불투명도를 변경하여 레코드가 업데이트되는 모습을 확인하세요.
**초기화**를 누르면 기본값으로 복원됩니다.

### 범위 제한 숫자 및 단위 타입

`Percent<0%, 100%, 5%>`는 순서대로 포함되는 최솟값, 포함되는 최댓값,
인스펙터 컨트롤 증분(step)을 선언합니다. 세 인수 모두 기본 타입의 단위를 사용합니다—예를 들어
재생 속도에는 `Number<0.25, 3, 0.05>`, 지연 시간에는 `Duration<0s, 2s, 50ms>`를 사용합니다.
`53%`와 같은 명시적 값도 범위 내에 있으면 여전히 유효하며, Ebi는 기본값과 재정의(override) 모두에 대해
범위를 검사합니다.

인수 이름을 지정하여 독립적으로 설정할 수 있습니다. 예를 들어
`Length<step=1pt>`는 길이를 제한 없이 유지하고 인스펙터 컨트롤에 1 pt 증분을 부여합니다.
`Length<12pt, step=1pt>`는 최솟값도 함께 설정합니다.
생략된 범위와 증분은 기본 타입의 설정을 사용합니다.

### 리플렉션 규칙

- 기본 키는 `relative/file.ebi::variable_name`(및 `style.fill`과 같은 중첩 필드 경로)입니다.
  변수 이름이 바뀌어도 저장된 재정의 값이 유지되도록 하려면 명시적인 `key="..."`를 설정하세요. 중복 키는 실패합니다.
- `reflect`는 모듈 최상위에서 한 번만 실행합니다. `sig` 선언의 오른쪽에는 이 호출만 두고 계산은 별도의 신호에서 처리합니다.

### 클립 간 값 공유

`let`에 `reflect`를 사용하면 편집 가능한 상수가 생깁니다. `sig`를 사용하면 소스도 연결할 수 있습니다. 최상위 선언 앞에 `export`를 붙이면 다른 클립과 값을 공유할 수 있습니다.

```ebi
export let accent = reflect(Color("red"))
mut progress = 0
export sig wave = progress * 0.5
<Box w-100 h-100 fill={accent} opacity={wave}/>
animate(progress, to=1, duration=2s)
```

**Signals**에서 같은 시퀀스의 호환되는 소스를 선택합니다. 순환하는 연결은 목록에 표시되지 않습니다. **Local**을 선택하면 로컬 값으로 돌아갑니다.
