# 컬렉션

리스트와 딕셔너리는 영속적(persistent)이며 스냅샷 간에 저장 공간을 공유합니다. 모든 수정 작업은 새 값을 반환하며, 기존 참조는 이전 내용을 그대로 유지합니다.

`value.len()`과 `len(value)`는 문자열, 리스트, 배열, 딕셔너리, 데이터 객체/배열, DataFrame 및 시리즈에서 서로 바꿔 가며 사용할 수 있습니다. 조회 작업에서도 `items.get(0)`이나 `data.keys()`와 같은 수신자(receiver) 구문을 사용합니다.

## 타입에서의 리스트 길이

`List<T, N>`은 정확히 `N`개의 요소를 가진 리스트를 나타냅니다. `N`을 생략하거나 `_`로 작성하면 길이가 지정되지 않습니다.

```ebi
let values = [1, 2, 3]                 # List<Number, 3>
let triple: List<Number, 3> = values
let arbitrary: List<Number> = values
let also_arbitrary: List<Number, _> = values
type Pair<T> = List<T, 2>
```

타입 검사기는 할당, 호출, 반환 및 타입이 지정된 읽기 전반에 걸쳐 알려진 길이를 강제합니다. `map`, `scan`, `sort`, `reverse`는 길이를 보존하며, `zip`은 더 짧은 길이를 취하고, `concat`은 길이를 더합니다.

## 리스트 연산

리스트 메서드는 새로운 불변 리스트를 반환하며, 이름 있는 콜백, 제네릭 콜백, 가드(guarded) 콜백 또는 익명 콜백을 인수로 받습니다. 예를 들어, `[1, 2].append(3).len()`은 `3`으로 평가됩니다.

```ebi-demo
fn square(value: Number): Number { return value * value }
fn positive(value: Number): Bool { return value > 0 }
fn combine(total: Number, value: Number): Number { return total + value }

let values = [-2, 1, 3, 3]
let squares = values.map(square)
let positives = values.filter(positive)
let total = values.fold(0, combine)
let running = values.scan(0, combine)
let distinct = values.sort().unique()
let insertion = distinct.bisect_right(3)
{squares=squares, positives=positives, total=total, running=running,
 distinct=distinct, insertion=insertion}
```

| 메서드 | 동작 |
| --- | --- |
| `append(v)` / `appendleft(v)` / `pop()` / `popleft()` | 리스트의 양쪽 끝에서 덱(deque) 스타일로 요소를 추가하거나 제거합니다. |
| `get(index)` / `replace_at(index, value)` | 안전한 읽기(`Option`) 또는 불변 요소 교체를 수행합니다. |
| `map(callback)` / `flat_map(callback)` | 각 항목을 변환합니다. `flat_map`은 반환된 리스트들을 하나로 연결합니다. |
| `filter(callback)` | 조건자(predicate)가 `true`를 반환하는 항목만 유지합니다. |
| `reduce(callback)` | 첫 번째 항목부터 순서대로 결합합니다(빈 리스트에서는 실패합니다). |
| `fold(initial, callback)` | 명시된 초깃값부터 순서대로 결합합니다. |
| `scan(initial, callback)` | 각 항목 처리 후의 누적값을 반환합니다(길이를 보존합니다). |
| `any` / `all` / `find` / `position` | 단락 평가(short-circuiting) 조건자입니다(`find`와 `position`은 `Option`을 반환합니다). |
| `enumerate()` / `zip(other)` | `{index, value}` 또는 `{left, right}` 레코드를 반환합니다(`zip`은 더 짧은 리스트의 길이에서 멈춥니다). |
| `take(count)` / `drop(count)` / `slice(start=..., end=..., step=...)` | 슬라이스 구문과 동일한 규칙으로 부분 리스트를 선택합니다. |
| `reverse()` | 원본을 변경하지 않고 순서를 반전합니다. |
| `sort(key=..., reverse=false)` | 안정 정렬(stable sort)을 수행합니다. 선택적인 스칼라 `key` 함수는 항목당 한 번씩 평가됩니다. |
| `unique(key=...)` | 입력 순서대로 각 스칼라 키의 첫 번째 등장 항목만 유지합니다. |
| `bisect_left(value, lo=..., hi=...)` | 오름차순으로 정렬된 입력에서 같은 키들 앞의 삽입 인덱스를 반환합니다. |
| `bisect_right(value, lo=..., hi=...)` | 오름차순으로 정렬된 입력에서 같은 키들 뒤의 삽입 인덱스를 반환합니다. |

## 슬라이싱과 배열

리스트나 `Array<T>`를 슬라이싱하려면 `items[start:end:step]`을 사용하세요. 끝 인덱스는 포함되지 않으며, 경계값은 모두 생략할 수 있고, 음수 경계값은 끝에서부터 세며, 음수 스텝은 역방향으로 이동합니다. 기본 스텝은 `1`입니다(스텝이 0이면 오류가 발생합니다).

```ebi
let items = [0, 1, 2, 3, 4]
let middle = items[1:4]      # [1, 2, 3]
let tail = items[-2:]        # [3, 4]
let every_other = items[::2] # [0, 2, 4]
let reversed = items[::-1]   # [4, 3, 2, 1]
```

연속된 슬라이스는 컬렉션 저장 공간을 공유합니다. `Array<T>`의 경우 슬라이싱은 첫 번째 축을 따라 동작하며 나머지 차원은 그대로 유지합니다.

## Dict, Counter, ChainMap 및 OrderedDict

- **`Dict`**는 문자열 키를 사용합니다. 수정하려면 `with_key(key, value)`와 `without_key(key)`를 사용하고, 없을 수 있는 키에는 `get(key)`(`settings.get("theme").unwrap(Data("light"))`)를 사용하며, 비정형 `Data`를 타입이 지정된 값으로 변환하려면 `decode<T>`를 사용하세요.

```ebi-demo
let settings = {"presentation": {"title": "Daily readings"}}
decode<String>(settings["presentation"]["title"])
```

- **`Counter`**는 문자열 리스트, 문자열(문자 단위로 개수 계산) 또는 부호 있는 개수의 딕셔너리를 받습니다. `Counter.count`는 없는 키에 대해 `0`을 반환하고, `Counter.update`와 `Counter.subtract`는 새 딕셔너리를 반환합니다. `Counter.total`은 음수 개수를 포함하며, `Counter.elements`는 양수 개수를 가진 키를 개수만큼 반복하고, `Counter.most_common`은 `{key, count}` 레코드를 반환합니다(동점일 때는 딕셔너리 키 순서로 정렬합니다).

```ebi-demo
let counts = Counter(["blue", "red", "blue", "green", "blue", "red"])
let updated = Counter.subtract(counts, ["red", "green"])
Counter.most_common(updated, 2)
```

- **`ChainMap`**은 딕셔너리 리스트를 첫 번째부터 마지막까지 순서대로 검색합니다(`ChainMap.get`, `ChainMap.flatten`). 우선순위가 더 높은 계층을 추가하려면 `appendleft`를 사용하세요.
- **`OrderedDict`**는 삽입 순서가 유지되는 `keys`와 `entries`를 보관하며, `OrderedDict.get`, `set`, `remove`와 함께 키를 맨 앞으로 이동하는 `move_to_end(last=false)`를 제공합니다.
