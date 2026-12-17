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
레코드나 리스트에 저장하거나, [GPU 셰이더](graphics/shaders.md)에 전달할 수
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
