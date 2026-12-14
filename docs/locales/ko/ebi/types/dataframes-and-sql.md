# DataFrame 및 SQL

Ebi에서는 `DataFrame` 열 연산이나 `query<T>`를 통한 내장 SQL을 사용하여 타입이 지정된 레코드 리스트를 변환할 수 있습니다. 두 방법 모두 [차트](../elements/charts.md)에 바로 사용할 수 있는 타입이 지정된 데이터를 생성합니다.

## DataFrame

```ebi-demo
type Shot = { name: String, frames: Number }
let shots: List<Shot> = [
    {name="Wide shot", frames=120},
    {name="Cutaway", frames=36},
    {name="Close-up", frames=72},
    {name="End card", frames=48}
]
let frame = DataFrame(shots)
let minimum_frames = reflect(48)
frame[frame["frames"] >= minimum_frames].sort_values("frames", ascending=false)
```

기준값을 조정하려면 **Minimum Frames**를 변경하세요. 행이나 열을 다시 타입이 지정된 `List`로 가져와야 할 때는 `.to_list()`를 호출하세요.

### 행과 열 연산

| 연산 | 용도 |
| --- | --- |
| `df["value"]` | 타입이 지정된 열(`Series`)을 추출합니다. |
| `df.select(["x", "y"])` | 특정 열만 유지합니다. |
| `df[df["value"] > 0]` | `df`에서 생성한 불리언 마스크로 행을 필터링합니다. |
| `df.assign(ratio=df["x"] / df["y"])` | 열을 추가하거나 교체합니다. |
| `df.sort_values("value", ascending=false)` | 행을 정렬합니다. |
| `df.head(5)`, `df.tail(5)` | 처음 또는 마지막 행을 가져옵니다. |
| `df.groupby("category").agg({value="sum"})` | 그룹별로 행을 집계합니다. |
| `df.merge(other, on="id", how="left")` | 키 열을 기준으로 프레임을 조인합니다. |
| `df["value"].mean()`, `.sum()`, `.count()`, `.min()`, `.max()` | 열을 요약합니다. |
| `df["value"].isna()`, `.fillna(0)` | 결측값을 감지하거나 대체합니다. |
| `df.dropna(subset=["value"])` | 선택한 열에 결측값이 있는 행을 제거합니다. |

모든 연산은 새로운 불변 `DataFrame`을 반환합니다. 열 이름은 리터럴이어야 하며, 불리언 마스크는 필터링 대상 프레임에서 생성된 것이어야 합니다.

## SQL 쿼리

타입이 지정된 하나 이상의 레코드 리스트에 대해 SQL을 실행하고 검증된 `List<T>`를 반환받으려면 `query<T>`를 사용하세요.

```ebi-demo
type Caption = { speaker: String, words: Number }
let captions: List<Caption> = [
    {speaker="Narrator", words=8},
    {speaker="Guest", words=15},
    {speaker="Host", words=23}
]
let minimum_words = reflect(10)
query<Caption>(
    "SELECT speaker, words FROM captions WHERE words >= {minimum_words} ORDER BY words",
    tables={captions=captions},
)
```

결과 행을 필터링하려면 **Minimum Words**를 변경하세요. SQL 문자열 내부에서 매개변수를 안전하게 바인딩하려면 `{value}`를 사용하고, 동적 식별자를 인용하려면 `SqlIdent(name)`을 사용하세요. `query<Caption>`은 반환된 열이 `Caption`과 일치하는지 검증합니다. null이 될 수 있는 열에는 `Option<T>`를 사용하고, 행 순서가 중요한 경우에는 항상 `ORDER BY`를 사용하세요.
