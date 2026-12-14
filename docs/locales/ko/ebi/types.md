# 데이터 타입

내장 타입에는 `Number`, `Bool`, `String`, `Color`, 숫자 단위, `Fraction`, `Element`, `Font`, `Random`, `Option<T>`, `List<T, N>`, `Array<T>`, `Dict`, `Data`, `DataFrame`, `Curve`, `Texture`, 레코드, 열거형(enum), 리터럴 유니온이 포함됩니다.

복합 타입과 도메인 타입에 대한 자세한 API:

- [컬렉션](types/collections.md) — `List<T, N>`, 슬라이싱, `Array<T>`, `Dict`, `Counter`, `ChainMap` 및 `OrderedDict`
- [DataFrame과 SQL](types/dataframes-and-sql.md) — `DataFrame`, `Series` 및 타입이 지정된 `query<T>` SQL 쿼리
- [색상](types/colors.md) — 색 공간, 혼합, 지각적 보정 및 변환
- [곡선](types/curves.md) — 키프레임 곡선과 기하학적 경로
- [텍스처](types/textures.md) — `Texture` 생성, 필터, 마스크 및 합성

## 숫자, 단위 및 정확한 연산

- **정확한 산술 연산:** 숫자와 시간은 검사된 유리수 연산을 사용하므로 타임라인에 부동소수점 오차가 누적되지 않습니다. `Fraction(num, den)`은 `.numerator`와 `.denominator`를 제공합니다.
- **기간(Duration):** `0.5s`, `250ms`, `7m`, `4m1s`, `1s250ms` (복합 단위는 `m`, `s`, `ms`의 내림차순으로 작성).
- **레이아웃과 각도:** `pt`, `px` (`96px == 72pt`), `%`, `deg`. 일치하지 않는 단위는 명시적으로 오류를 발생시킵니다.
- **벡터와 행렬:** 숫자 `List`는 요소별 산술 연산, `dot`, `norm`, `cross`, `concat(a, b)`를 지원합니다. 행 우선 중첩 리스트(`List<List<Number, 3>, 2>`)는 행렬 `*`, `transpose`, `inverse`(최대 64×64)를 지원합니다.

### 스칼라 캐스트와 변환

함수 호출은 먼저 정확한 타입 일치를 시도하고, 그다음 인수당 하나의 지원되는 스칼라 캐스트를 허용합니다(예: `Number` 매개변수에 `"1.5"` 전달). 유효하지 않은 문자열은 변환 오류로 실패합니다.

- `Duration`은 `Number` 매개변수에 전달되거나, `Number` 표현식에서 반환되거나, `2 + 500ms` 또는 `500ms < 1`처럼 산술/비교 연산에 함께 사용될 때 정확한 초 단위로 변환됩니다. 기간에 숫자를 곱하거나 나누어 스케일링하면 `Duration`이 반환되며, 두 기간을 나누면 단위가 없는 비율이 반환됩니다.
- `Duration` 매개변수에 전달된 `Number`는 초 단위로 해석됩니다(`wait(0.5)`는 `500ms` 동안 대기합니다).
- `Number` 또는 `Duration`을 `String` 매개변수에 전달하면 `str(value)`처럼 포매팅됩니다(기본 기간 형식은 `"1s500ms"`와 같은 초 및 밀리초 형태이거나 `"1/3s"`와 같은 정확한 분수 형태입니다). 두 절(clause)에 동일한 횟수의 캐스트가 필요한 경우, Ebi는 문자열 변환이 더 적은 쪽을 우선 선택합니다.

명시적 생성자와 파서:

- `float(value)` — 소수 문자열이나 기간 문자열을 파싱하고 기간을 초 단위로 변환합니다.
- `int(value)` — 정수 문자열이나 기간 문자열을 파싱하고, 숫자는 0 방향으로 버림하며, 불리언은 `0` 또는 `1`로 변환합니다.
- `bool(value)` — 0 또는 0이 아닌 숫자와 `"false"`/`"true"` 문자열을 변환합니다.
- `Duration(value)` — 초 단위를 변환하거나 `"1s500ms"`처럼 단위가 포함된 문자열을 파싱합니다.
- `try_int`, `try_float`, `try_bool`, `try_duration` — 파싱이 실패할 수 있는 경우 `Option<T>`를 반환합니다.
- `str(value, format=...)` — 모든 값을 텍스트로 포매팅합니다.

## 문자열과 포매팅

일반 문자열은 `f` 접두사 없이도 표현식 보간과 Python 스타일의 형식 지정을 지원합니다. 원시 문자열 `r"..."`은 표준 이스케이프(`\n`, `\"`)를 유지하면서 중괄호를 리터럴 그대로 유지합니다. 중괄호 자체를 쓰려면 중괄호를 두 번 겹쳐 씁니다. 삼중 따옴표(`"""..."""` / `'''...'''`)는 여러 줄 텍스트를 그대로 유지합니다.

```ebi-demo
let num = 42
let binary = "bits={num:08b}"
let fraction = "share={0.125:.1%}"
let literal = r"{this is literal text}"
mut count = 1
sig caption = "count={count}"
count = 2
{binary=binary, fraction=fraction, literal=literal, caption=caption}
```

`str(value, format="08b")`도 동일한 포매터를 사용합니다(`b`, `o`, `x`, `X`, `d`, `c`, `f`, `F`, `e`, `E`, `g`, `G`, `%`, `conversion="s"|"r"|"a"`, 정렬, 채움 문자, 부호, 정밀도를 지원하며 로캘 `n`은 거부됩니다).

문자열 메서드는 유니코드 스칼라 값 단위로 동작합니다: `len()`(또는 `len(text)`), `trim()`, `split(separator)`(비어 있지 않은 구분자 사용, 빈 조각 유지), `replace(from, to)`, 그리고 `pad_start` / `pad_end` / `pad_center(width, fill?)`(단일 문자 채움, 기본값은 공백).

## 레코드, 열거형, 옵션 및 유니온

레코드 타입은 구조적(structural)이며 `&`와 `-`로 합성할 수 있습니다:

```ebi
type RunInfo = { run: String, n: Number }
type Measurements = { x: Number, y: Number }
type Sample = RunInfo & Measurements
type Coordinates = Sample - RunInfo
```

- **열거형(Enum)** 은 페이로드와 모든 경우를 검사하는(exhaustive) [`match`](syntax.md#match-statements)를 지원합니다.
- **`Option<T>`** 는 선택적 값(`Some` / `None`)을 나타냅니다. 값을 추출하거나 기본값으로 대체하려면 `option.unwrap(default)`를 사용하세요.
- **문자열 리터럴 유니온**은 닫힌 선택지 집합을 정의하며 `type`으로 이름을 붙일 수 있습니다:

```ebi-demo
type Variant = "before" | "after"
fn select_variant(variant: Variant): Variant { return variant }
select_variant("before")
```

표준 라이브러리는 `Easing`과 `EditAnimation`을 제공하며, `type AnimationType = "type" | "morph"`처럼 더 좁은 범위의 별칭을 직접 정의할 수도 있습니다.

## 난수 값

`Random(seed=42)`는 결정론적 난수 소스를 생성합니다(시드 기본값은 `0`). 시드와 샘플 인덱스는 음이 아닌 64비트 정수입니다. 각 메서드는 명시적인 샘플 인덱스를 받으므로, 어떤 순서로 샘플링하더라도 동일한 결과를 얻습니다:

```ebi-demo
let rng = Random(seed = 42)
let x = rng.number(0, min = -40%, max = 40%)
let count = rng.integer(1, min = 1, max = 5)
let visible = rng.chance(2, probability = 0.75)
let direction = rng.choose(3, [-1, 1])
{x=x, count=count, visible=visible, direction=direction}
```

`number`와 `integer`는 `min`을 포함하고 `max`를 제외합니다. 범위가 없으면 `number`는 `[0, 1)`에서 샘플링하며, 백분율, 기간 또는 각도를 직접 샘플링하려면 일치하는 단위의 범위를 전달하세요. `integer`는 양쪽 범위가 모두 필요하고, `chance`는 `[0, 1]` 범위의 확률을 받으며, `choose`는 비어 있지 않은 리스트나 배열에서 항목 하나를 선택합니다.
