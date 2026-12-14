# 문법

## 문, 블록 및 주석

* 블록은 중괄호 `{ ... }`를 사용합니다. 들여쓰기는 문법적으로 의미를 가지지 않습니다.
* 문(statement)은 세미콜론으로 끝내거나, 다음 토큰이 문을 이어갈 수 없는 위치의 줄 바꿈으로 끝냅니다. `(` 또는 `[`로 시작하는 새 줄은 호출 또는 인덱스 표현식을 이어갑니다. 그 위치에서 별도의 문을 시작하려면 세미콜론을 사용하세요.
* 반환값은 `return`과 같은 줄에 두거나, 여러 줄로 된 값을 반환할 때는 해당 줄에서 괄호를 여세요. 값 없이 단독으로 사용한 `return`은 `Unit`을 반환합니다.
* 주석은 문자열 밖에서 `#`으로 시작해 줄 끝까지 이어집니다(16진수 색상은 반드시 따옴표로 감싸야 합니다: `Color("#3584e4")`). 함수 바로 위에 연속으로 작성된 `#` 또는 `##` 줄은 [함수 문서](functions.md#function-documentation)가 됩니다.
* 이름 지정 인수와 레코드 값은 `=`를 사용합니다(`wait(duration=1s)`, `{ field = value }`). 콜론은 타입을 선언하거나(`name: Type`) 딕셔너리 항목을 구분할 때(`{"key": value}`) 사용합니다.
* 시그니처에서 `?`는 선택적 인수를 나타냅니다(`name?: String`).
* `"home" / "user"`는 호스트 플랫폼의 경로 규칙에 따라 경로 세그먼트를 결합합니다(Unix에서는 `"home/user"`, Windows에서는 `home\user`).

## 조건문

조건 분기에는 `if ready { ... }` 또는 `if (ready) { ... }`를 사용하고, `else if`로 분기를 이어 붙입니다. 값을 선택할 때는 `ready ? 1 : 0`을 사용하며, 선택된 분기만 실행됩니다. `a ? 1 : b ? 2 : 3`과 같은 중첩 조건식은 `a ? 1 : (b ? 2 : 3)`으로 묶입니다.

## Match 문

문자열이나 열거형(enum) 값에 따라 분기하려면 `match`를 사용합니다. 각 `case`는 블록을 가지며, 일치하는 블록만 실행됩니다. 열거형 배리언트(variant)는 `case Variant(binding) { ... }`로 페이로드를 바인딩합니다. 나머지 모든 값을 처리하려면 마지막에 `case _`를 사용하세요. 제한되지 않은 `String` 타입에는 기본 분기(fallback)가 필수입니다.

```ebi-demo
fn priority(status: String): Number {
    match status {
        case "urgent" { return 0 }
        case "normal" { return 1 }
        case _ { return 2 }
    }
}
priority("urgent")
```

## 반복문과 모듈

* `for item in collection { ... }`와 `repeat count { ... }`는 횟수가 제한된 준비 루프(preparation loop)를 실행합니다. 재귀 호출은 허용되지 않습니다.
* `import`는 현재 모듈을 기준으로 상대 경로의 모듈을 찾고 순환 참조를 검사합니다. 임포트된 모듈은 애니메이션을 자동으로 재생하지 않습니다.

## XML 태그 문법

XML 태그는 내장 [요소](elements.md)나 사용자 정의 [함수](functions.md) 등 모든 함수를 이름 지정 인수와 함께 호출합니다. 함수는 어떤 타입이든 반환할 수 있습니다.

```ebi-demo
fn badge(numeric: Number, mode: "short" | "long", label: String, active: Bool): String {
    return "{label} {numeric} {mode} {active}"
}

<badge numeric-1 mode-short label="Take" active />
```

* 속성명만 단독으로 `active`처럼 쓰면 `true`가 전달되고, `Bool` 인수를 생략하면 `false`가 전달됩니다. 계산된 값을 전달하려면 `active={expression}`을 사용하세요.
* 숫자 인수는 `numeric-1`, 음수의 경우 `numeric--1` 또는 `width-24pt`처럼 단위를 붙인 축약 표기를 사용할 수 있습니다.
* 문자열 리터럴 유니온 선택지는 `mode-short` 형태로 작성할 수 있습니다. 제한되지 않은 `String`에는 `label="Take"`처럼 작성하세요.
* 스타일 유틸리티도 동일한 매개변수 이름에 매핑됩니다. 예를 들어 `w-24`는 포인트 단위의 `width` 인수를 전달합니다.

태그 사이의 중첩된 콘텐츠는 `children` 리스트로 전달됩니다. 요소 리스트 안의 일반 텍스트는 `Text` 요소가 됩니다. 대신 `String` 값을 전달하려면 문자열 표현식을 중괄호로 감싸세요(`{"hello"}`). 제네릭 함수는 인수와 자식 요소로부터 타입 인수를 추론하거나, 태그에 명시적인 타입 인수를 받을 수 있습니다:

```ebi-demo
fn collect<T>(children: List<T>): List<T> { return children }
fn identity<T>(value: T): T { return value }

<collect>
    <identity<Number> value-3 />
    {4}
</collect>
```

인라인 자식 함수는 애니메이션이 적용된 속성을 가진 고정 요소를 반환할 수 있습니다. 해당 값들을 `sig` 매개변수로 전달하고 자식 요소의 속성에 사용하세요.
