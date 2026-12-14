# Obiekty DataFrame i SQL

Ebi pozwala przekształcać typowane listy rekordów za pomocą operacji kolumnowych
na `DataFrame` lub osadzonego języka SQL poprzez `query<T>`. Oba podejścia
wytwarzają typowane dane gotowe do użycia w [Wykresach](../elements/charts.md).

## Obiekty DataFrame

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

Zmień wartość **Minimalna liczba klatek**, aby dostosować próg odcięcia. Wywołaj
`.to_list()`, gdy potrzebujesz z powrotem wierszy lub kolumny jako typowanej
listy `List`.

### Operacje na wierszach i kolumnach

| Operacja | Przeznaczenie |
| --- | --- |
| `df["value"]` | Wyodrębnia typowaną kolumnę (`Series`). |
| `df.select(["x", "y"])` | Zachowuje wskazane kolumny. |
| `df[df["value"] > 0]` | Filtruje wiersze za pomocą maski logicznej utworzonej z `df`. |
| `df.assign(ratio=df["x"] / df["y"])` | Dodaje lub zastępuje kolumnę. |
| `df.sort_values("value", ascending=false)` | Sortuje wiersze. |
| `df.head(5)`, `df.tail(5)` | Pobiera pierwsze lub ostatnie wiersze. |
| `df.groupby("category").agg({value="sum"})` | Agreguje wiersze w ramach grup. |
| `df.merge(other, on="id", how="left")` | Łączy ramki danych na podstawie kolumny kluczowej. |
| `df["value"].mean()`, `.sum()`, `.count()`, `.min()`, `.max()` | Podsumowuje kolumnę. |
| `df["value"].isna()`, `.fillna(0)` | Wykrywa lub zastępuje brakujące wartości. |
| `df.dropna(subset=["value"])` | Usuwa wiersze zawierające brakujące wartości w wybranych kolumnach. |

Każda operacja zwraca nową niemodyfikowalną ramkę `DataFrame`. Nazwy kolumn
muszą być literałami, a maski logiczne muszą pochodzić z filtrowanej ramki.

## Zapytania SQL

Użyj `query<T>`, aby wykonać zapytanie SQL na jednej lub kilku typowanych listach
rekordów i otrzymać zweryfikowaną listę `List<T>`:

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

Zmień wartość **Minimalna liczba słów**, aby przefiltrować wiersze wynikowe.
Użyj `{value}` wewnątrz napisu SQL do bezpiecznego wiązania parametrów lub
`SqlIdent(name)` do cytowania dynamicznego identyfikatora. `query<Caption>`
sprawdza, czy zwracane kolumny pasują do `Caption`. Użyj `Option<T>` dla kolumn
mogących przyjmować wartość null oraz `ORDER BY` zawsze wtedy, gdy kolejność
wierszy ma znaczenie.
