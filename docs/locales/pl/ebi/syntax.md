# Składnia

## Instrukcje, bloki i komentarze

* Bloki używają nawiasów klamrowych `{ ... }`. Wcięcia mają charakter wyłącznie
  kosmetyczny.
* Zakończ instrukcję średnikiem lub znakiem nowej linii w miejscu, w którym
  kolejny token nie może jej kontynuować. Nowy wiersz zaczynający się od `(`
  lub `[` kontynuuje wywołanie lub wyrażenie indeksowania; użyj średnika, aby
  rozpocząć w tym miejscu osobną instrukcję.
* Umieść zwracaną wartość w tym samym wierszu co `return` lub otwórz nawias w
  tym wierszu dla wartości wielowierszowej. Samo `return` zwraca `Unit`.
* Komentarze poza ciągami znaków zaczynają się od `#` i trwają do końca wiersza
  (kolory szesnastkowe muszą być ujęte w cudzysłów: `Color("#3584e4")`). Kolejne
  wiersze `#` lub `##` nad funkcją stają się
  [dokumentacją funkcji](functions.md#function-documentation).
* Argumenty nazwane i wartości rekordów używają `=` (`wait(duration=1s)`,
  `{ field = value }`). Dwukropki deklarują typy (`name: Type`) i oddzielają
  wpisy słownika (`{"key": value}`).
* W sygnaturach `?` oznacza argument opcjonalny (`name?: String`).
* `"home" / "user"` łączy segmenty ścieżki zgodnie z regułami ścieżek platformy
  hosta (`"home/user"` w systemie Unix, `home\user` w systemie Windows).

## Instrukcje warunkowe

Użyj `if ready { ... }` lub `if (ready) { ... }` i łącz gałęzie za pomocą
`else if`. Użyj `ready ? 1 : 0`, aby wybrać wartość; wykonywana jest tylko
wybrana gałąź. Zagnieżdżone wyrażenia warunkowe, takie jak `a ? 1 : b ? 2 : 3`,
są grupowane jako `a ? 1 : (b ? 2 : 3)`.

## Instrukcje match

Użyj `match`, aby rozgałęzić wykonanie na podstawie wartości ciągu znaków lub
typu wyliczeniowego (enum). Każda gałąź `case` ma blok i wykonywany jest tylko
pasujący blok. Warianty wyliczeniowe wiążą dane za pomocą
`case Variant(binding) { ... }`. Użyj końcowego `case _` dla pozostałych
wartości; dla nieograniczonego typu `String` gałąź rezerwowa jest wymagana.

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

## Pętle i moduły

* `for item in collection { ... }` oraz `repeat count { ... }` uruchamiają
  ograniczone pętle przygotowawcze. Rekurencja jest odrzucana.
* `import` rozwiązuje moduły względem bieżącego modułu i sprawdza występowanie
  cykli. Zaimportowane moduły nigdy nie odtwarzają animacji automatycznie.

## Składnia znaczników XML

Znacznik XML wywołuje dowolną funkcję — wbudowane [elementy](elements.md) lub
zdefiniowane przez użytkownika [funkcje](functions.md) — z argumentami
nazwanymi. Funkcja może zwracać dowolny typ.

```ebi-demo
fn badge(numeric: Number, mode: "short" | "long", label: String, active: Bool): String {
    return "{label} {numeric} {mode} {active}"
}

<badge numeric-1 mode-short label="Take" active />
```

* Samo `active` przekazuje wartość `true`; pominięcie argumentu typu `Bool`
  przekazuje `false`. Użyj `active={expression}` dla wartości obliczanej.
* Argument liczbowy może używać zapisu `numeric-1`, `numeric--1` dla wartości
  ujemnych lub jednostki takiej jak `width-24pt`.
* Wybór z unii literałów ciągów znaków może używać zapisu `mode-short`. Dla
  nieograniczonego typu `String` napisz `label="Take"`.
* Narzędzia stylowania mapują na te same nazwy parametrów — na przykład `w-24`
  przekazuje argument `width` w punktach.

Zagnieżdżona zawartość między znacznikami jest przekazywana jako lista
`children`. Zwykły tekst na liście elementów staje się elementem `Text`; ujmij
wyrażenie tekstowe w nawiasy klamrowe (`{"hello"}`), aby zamiast tego przekazać
wartość typu `String`. Funkcje generyczne wnioskują argumenty typów na
podstawie argumentów i elementów podrzędnych albo przyjmują jawne argumenty
typów w znaczniku:

```ebi-demo
fn collect<T>(children: List<T>): List<T> { return children }
fn identity<T>(value: T): T { return value }

<collect>
    <identity<Number> value-3 />
    {4}
</collect>
```

Wbudowana funkcja potomna (inline) może zwracać stały element z animowanymi
właściwościami. Przekaż te wartości jako parametry `sig` i użyj ich we
właściwościach elementu potomnego.
