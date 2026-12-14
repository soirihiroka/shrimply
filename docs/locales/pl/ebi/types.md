# Typy danych

Typy wbudowane obejmują `Number`, `Bool`, `String`, `Color`, jednostki liczbowe,
`Fraction`, `Element`, `Font`, `Random`, `Option<T>`, `List<T, N>`, `Array<T>`,
`Dict`, `Data`, `DataFrame`, `Curve`, `Texture`, rekordy, typy wyliczeniowe
(enum) oraz unie literałów.

Szczegółowe interfejsy API dla typów złożonych i domenowych:

- [Kolekcje](types/collections.md) — `List<T, N>`, wycinki, `Array<T>`, `Dict`, `Counter`, `ChainMap` i `OrderedDict`
- [DataFrame i SQL](types/dataframes-and-sql.md) — `DataFrame`, `Series` i typowane zapytania SQL `query<T>`
- [Kolory](types/colors.md) — przestrzenie barw, mieszanie, korekty percepcyjne i konwersje
- [Krzywe](types/curves.md) — krzywe klatek kluczowych i ścieżki geometryczne
- [Tekstury](types/textures.md) — tworzenie `Texture`, filtry, maski i komponowanie

## Liczby, jednostki i dokładna matematyka

- **Dokładna arytmetyka:** liczby i czas używają kontrolowanej arytmetyki
  wymiernej, dzięki czemu osie czasu nigdy nie kumulują dryfu
  zmiennoprzecinkowego. `Fraction(num, den)` udostępnia `.numerator` i
  `.denominator`.
- **Czasy trwania:** `0.5s`, `250ms`, `7m`, `4m1s`, `1s250ms` (jednostki złożone
  w kolejności malejącej: `m`, `s`, `ms`).
- **Układ i kąty:** `pt`, `px` (`96px == 72pt`), `%`, `deg`. Niezgodne jednostki
  powodują jawny błąd.
- **Wektory i macierze:** liczbowe listy `List` obsługują arytmetykę po
  elementach, `dot`, `norm`, `cross` oraz `concat(a, b)`. Zagnieżdżone listy
  wierszowe (`List<List<Number, 3>, 2>`) obsługują mnożenie macierzy `*`,
  `transpose` i `inverse` (do 64×64).

### Rzutowania i konwersje skalarne

Wywołania funkcji najpierw próbują dokładnego dopasowania typu, a następnie
dopuszczają jedno obsługiwane rzutowanie skalarne na argument (na przykład
przekazanie `"1.5"` do parametru `Number`). Nieprawidłowy ciąg znaków kończy
się błędem konwersji.

- Wartość `Duration` konwertuje się na dokładną liczbę sekund po przekazaniu do
  parametru `Number`, zwróceniu z wyrażenia `Number` lub zmieszaniu w operacjach
  arytmetycznych/porównaniach, takich jak `2 + 500ms` czy `500ms < 1`.
  Skalowanie czasu trwania przez liczbę zwraca `Duration`; podzielenie dwóch
  czasów trwania zwraca bezwymiarowy stosunek.
- Wartość `Number` przekazana do parametru `Duration` jest interpretowana jako
  sekundy (`wait(0.5)` czeka `500ms`).
- Przekazanie `Number` lub `Duration` do parametru `String` formatuje wartość
  tak jak `str(value)` (domyślne formatowanie czasu trwania używa sekund i
  milisekund, np. `"1s500ms"`, lub dokładnych ułamków, np. `"1/3s"`). Gdy dwie
  klauzule wymagają tej samej liczby rzutowań, Ebi preferuje mniejszą liczbę
  konwersji na ciąg znaków.

Jawne konstruktory i parsery:

- `float(value)` — parsuje ciągi dziesiętne lub czasu trwania i konwertuje czasy
  trwania na sekundy.
- `int(value)` — parsuje ciągi całkowite lub czasu trwania, obcina liczby w
  stronę zera i konwertuje wartości logiczne na `0` lub `1`.
- `bool(value)` — konwertuje zerowe/niezerowe liczby oraz ciągi `"false"`/`"true"`.
- `Duration(value)` — konwertuje sekundy lub parsuje ciągi z jednostkami, takie
  jak `"1s500ms"`.
- `try_int`, `try_float`, `try_bool`, `try_duration` — zwracają `Option<T>`, gdy
  parsowanie może się nie powieść.
- `str(value, format=...)` — formatuje dowolną wartość jako tekst.

## Ciągi znaków i formatowanie

Zwykłe ciągi znaków interpolują wyrażenia oraz specyfikacje formatu w stylu
Pythona bez prefiksu `f`. Surowe ciągi `r"..."` zachowują nawiasy klamrowe
dosłownie, zachowując standardowe sekwencje ucieczki (`\n`, `\"`). Podwójne
nawiasy klamrowe zapisują dosłowne nawiasy klamrowe. Potrójne cudzysłowy
(`"""..."""` / `'''...'''`) zachowują tekst wielowierszowy.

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

`str(value, format="08b")` używa tego samego formatera (`b`, `o`, `x`, `X`, `d`,
`c`, `f`, `F`, `e`, `E`, `g`, `G`, `%`, `conversion="s"|"r"|"a"`, wyrównanie,
wypełnienie, znak i precyzja; ustawienie regionalne `n` jest odrzucane).

Metody ciągów znaków działają na wartościach skalarnych Unicode: `len()` (lub
`len(text)`), `trim()`, `split(separator)` (niepusty separator, zachowuje puste
fragmenty), `replace(from, to)` oraz `pad_start` / `pad_end` /
`pad_center(width, fill?)` (wypełnienie pojedynczym znakiem, domyślnie spacja).

## Rekordy, typy wyliczeniowe, opcje i unie

Typy rekordowe są strukturalne i łączą się za pomocą `&` oraz `-`:

```ebi
type RunInfo = { run: String, n: Number }
type Measurements = { x: Number, y: Number }
type Sample = RunInfo & Measurements
type Coordinates = Sample - RunInfo
```

- **Typy wyliczeniowe (enum)** obsługują ładunki danych i wyczerpujące
  dopasowanie [`match`](syntax.md#match-statements).
- **`Option<T>`** reprezentuje wartość opcjonalną (`Some` / `None`). Użyj
  `option.unwrap(default)`, aby wyodrębnić wartość lub użyć wartości domyślnej.
- **Unie literałów ciągów znaków** definiują zamknięte zbiory wyborów i mogą
  być nazywane za pomocą `type`:

```ebi-demo
type Variant = "before" | "after"
fn select_variant(variant: Variant): Variant { return variant }
select_variant("before")
```

Biblioteka standardowa udostępnia `Easing` oraz `EditAnimation`, a możesz też
definiować węższe aliasy, takie jak `type AnimationType = "type" | "morph"`.

## Wartości losowe

`Random(seed=42)` tworzy deterministyczne źródło losowości (ziarno domyślnie
wynosi `0`). Ziarna i indeksy próbek są nieujemnymi 64-bitowymi liczbami
całkowitymi. Każda metoda przyjmuje jawny indeks próbki, dzięki czemu
próbkowanie w dowolnej kolejności daje identyczne wyniki:

```ebi-demo
let rng = Random(seed = 42)
let x = rng.number(0, min = -40%, max = 40%)
let count = rng.integer(1, min = 1, max = 5)
let visible = rng.chance(2, probability = 0.75)
let direction = rng.choose(3, [-1, 1])
{x=x, count=count, visible=visible, direction=direction}
```

`number` i `integer` obejmują `min` i wykluczają `max`. Bez podanych granic
`number` losuje z przedziału `[0, 1)`; przekaż pasujące granice z jednostkami,
aby bezpośrednio losować wartości procentowe, czasy trwania lub kąty. `integer`
wymaga obu granic, `chance` przyjmuje prawdopodobieństwo z przedziału `[0, 1]`,
a `choose` wybiera jeden element z niepustej listy lub tablicy.
