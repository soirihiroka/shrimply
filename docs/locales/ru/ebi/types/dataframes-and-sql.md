# DataFrame и SQL

Ebi позволяет преобразовывать типизированные списки записей с помощью операций над столбцами `DataFrame` или встроенного SQL через `query<T>`. Оба подхода формируют типизированные данные, готовые для [диаграмм](../elements/charts.md).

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

Измените **Минимум кадров**, чтобы настроить порог отсечения. Вызовите `.to_list()`, когда нужно получить строки или столбец обратно в виде типизированного `List`.

### Операции со строками и столбцами

| Операция | Назначение |
| --- | --- |
| `df["value"]` | Извлечение типизированного столбца (`Series`). |
| `df.select(["x", "y"])` | Сохранение указанных столбцов. |
| `df[df["value"] > 0]` | Фильтрация строк с помощью логической маски, построенной из `df`. |
| `df.assign(ratio=df["x"] / df["y"])` | Добавление или замена столбца. |
| `df.sort_values("value", ascending=false)` | Сортировка строк. |
| `df.head(5)`, `df.tail(5)` | Получение первых или последних строк. |
| `df.groupby("category").agg({value="sum"})` | Агрегирование строк по группам. |
| `df.merge(other, on="id", how="left")` | Объединение фреймов по ключевому столбцу. |
| `df["value"].mean()`, `.sum()`, `.count()`, `.min()`, `.max()` | Вычисление сводных статистик по столбцу. |
| `df["value"].isna()`, `.fillna(0)` | Обнаружение или замена отсутствующих значений. |
| `df.dropna(subset=["value"])` | Удаление строк с отсутствующими значениями в выбранных столбцах. |

Каждая операция возвращает новый неизменяемый `DataFrame`. Имена столбцов должны быть литералами, а логические маски должны относиться к фильтруемому фрейму.

## SQL-запросы

Используйте `query<T>` для выполнения SQL-запросов к одному или нескольким типизированным спискам записей и получения проверенного `List<T>`:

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

Измените **Минимум слов**, чтобы отфильтровать строки результата. Используйте `{value}` внутри строки SQL для безопасной привязки параметров или `SqlIdent(name)` для экранирования динамического идентификатора. `query<Caption>` проверяет соответствие возвращаемых столбцов типу `Caption`. Используйте `Option<T>` для столбцов, допускающих `null`, и `ORDER BY` во всех случаях, когда важен порядок строк.
