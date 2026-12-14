# Kolekcje

Listy i słowniki są strukturami trwałymi i współdzielą pamięć między migawkami:
każda modyfikacja zwraca nową wartość, podczas gdy istniejące referencje
zachowują swoją poprzednią zawartość.

`value.len()` i `len(value)` działają zamiennie na napisach, listach, tablicach,
słownikach, obiektach/tablicach danych, obiektach `DataFrame` oraz seriach.
Wyszukiwania również używają składni z odbiorcą, takiej jak `items.get(0)` i
`data.keys()`.

## Długości list w typach

`List<T, N>` opisuje listę o dokładnie `N` elementach. Pominięcie `N` lub
wpisanie `_` pozostawia długość nieokreśloną:

```ebi
let values = [1, 2, 3]                 # List<Number, 3>
let triple: List<Number, 3> = values
let arbitrary: List<Number> = values
let also_arbitrary: List<Number, _> = values
type Pair<T> = List<T, 2>
```

Kontroler typów wymusza znane długości w przypisaniach, wywołaniach, zwracanych
wartościach oraz odczytach typowanych. `map`, `scan`, `sort` i `reverse`
zachowują długość; `zip` przyjmuje długość krótszej listy; `concat` sumuje
długości.

## Operacje na listach

Metody list zwracają nowe niemodyfikowalne listy i akceptują nazwane,
generyczne, strzeżone lub anonimowe funkcje zwrotne. Na przykład
`[1, 2].append(3).len()` daje wynik `3`.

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

| Metoda | Działanie |
| --- | --- |
| `append(v)` / `appendleft(v)` / `pop()` / `popleft()` | Modyfikacje w stylu kolejki dwukierunkowej na obu końcach listy. |
| `get(index)` / `replace_at(index, value)` | Bezpieczny odczyt (`Option`) lub niemutowalna podmiana elementu. |
| `map(callback)` / `flat_map(callback)` | Przekształca każdy element; `flat_map` łączy zwrócone listy. |
| `filter(callback)` | Zachowuje elementy, dla których predykat zwraca `true`. |
| `reduce(callback)` | Łączy elementy począwszy od pierwszego (kończy się błędem dla pustej listy). |
| `fold(initial, callback)` | Łączy elementy, zaczynając od jawnej wartości początkowej. |
| `scan(initial, callback)` | Zwraca akumulator po każdym elemencie (zachowuje długość). |
| `any` / `all` / `find` / `position` | Predykaty ze skróconym wartościowaniem (`find` i `position` zwracają `Option`). |
| `enumerate()` / `zip(other)` | Zwraca rekordy `{index, value}` lub `{left, right}` (`zip` zatrzymuje się na krótszej liście). |
| `take(count)` / `drop(count)` / `slice(start=..., end=..., step=...)` | Wybiera podlisty według tych samych reguł co składnia wycinków. |
| `reverse()` | Odwraca kolejność bez mutowania źródła. |
| `sort(key=..., reverse=false)` | Sortowanie stabilne; opcjonalna skalarna funkcja `key` jest wywoływana raz dla każdego elementu. |
| `unique(key=...)` | Zachowuje pierwsze wystąpienie każdego klucza skalarnego w kolejności wejściowej. |
| `bisect_left(value, lo=..., hi=...)` | Indeks wstawienia przed równymi kluczami w danych posortowanych rosnąco. |
| `bisect_right(value, lo=..., hi=...)` | Indeks wstawienia po równych kluczach w danych posortowanych rosnąco. |

## Wycinki i tablice

Użyj `items[start:end:step]`, aby wyciąć fragment listy lub `Array<T>`. Koniec
przedziału jest wyłączny, każdą granicę można pominąć, granice ujemne liczą od
końca, a ujemny krok przechodzi wstecz. Domyślny krok to `1` (krok zerowy jest
błędem).

```ebi
let items = [0, 1, 2, 3, 4]
let middle = items[1:4]      # [1, 2, 3]
let tail = items[-2:]        # [3, 4]
let every_other = items[::2] # [0, 2, 4]
let reversed = items[::-1]   # [4, 3, 2, 1]
```

Ciągłe wycinki współdzielą pamięć kolekcji. W przypadku `Array<T>` wycinanie
działa wzdłuż pierwszej osi i zachowuje pozostałe wymiary.

## Dict, Counter, ChainMap i OrderedDict

- **`Dict`** używa kluczy będących napisami. Użyj `with_key(key, value)` oraz
  `without_key(key)` do modyfikacji, `get(key)` dla kluczy, które mogą nie
  istnieć (`settings.get("theme").unwrap(Data("light"))`), oraz `decode<T>` do
  konwersji nieustrukturyzowanych danych `Data` na wartość typowaną:

```ebi-demo
let settings = {"presentation": {"title": "Daily readings"}}
decode<String>(settings["presentation"]["title"])
```

- **`Counter`** przyjmuje listę napisów, napis (zliczany znak po znaku) lub
  słownik zliczeń ze znakiem. `Counter.count` zwraca `0` dla brakujących kluczy;
  `Counter.update` i `Counter.subtract` zwracają nowe słowniki;
  `Counter.total` uwzględnia ujemne zliczenia; `Counter.elements` powtarza
  klucze o dodatnich zliczeniach; `Counter.most_common` zwraca rekordy
  `{key, count}` (rozstrzygając remisy według kolejności kluczy w słowniku):

```ebi-demo
let counts = Counter(["blue", "red", "blue", "green", "blue", "red"])
let updated = Counter.subtract(counts, ["red", "green"])
Counter.most_common(updated, 2)
```

- **`ChainMap`** przeszukuje listę słowników od pierwszego do ostatniego
  (`ChainMap.get`, `ChainMap.flatten`). Użyj `appendleft`, aby dodać warstwę
  o wyższym priorytecie.
- **`OrderedDict`** przechowuje `keys` i `entries` w kolejności wstawiania,
  udostępniając `OrderedDict.get`, `set`, `remove` oraz `move_to_end(last=false)`
  do przeniesienia klucza na początek.
