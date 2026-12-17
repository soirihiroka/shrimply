# Wyrażenia właściwości

Użyj przycisku kodu obok właściwości w inspektorze, aby sterować nią za pomocą języka
[Ebi](syntax.md). Wyrażenie otrzymuje zwykłą lub animowaną klatkami kluczowymi wartość
`value` właściwości i jest obliczane dla bieżącego czasu klipu; ostatnie wyrażenie zwraca
nową wartość.

```ebi
value + sin(t)
```

Informacje o wbudowanych podpowiedziach AI podczas edycji wyrażeń w aplikacji desktopowej znajdziesz w opisie
[integracji z GitHub Copilot](../editor/integrations/copilot.md).

## Pisanie wyrażeń

Użyj `return`, gdy skrypt się rozgałęzia. Nawiasy wokół warunków są opcjonalne:

```ebi
if t < 1s {
    return value
} else if t < 2s {
    return value * 2
}
value * 3
```

Użyj `condition ? yes : no`, aby wybrać wartość; wykonywana jest tylko wybrana gałąź:

```ebi
t < 1 ? 0 : 100
```

Wyrażenia właściwości obsługują matematykę, listy, typowane funkcje, zmienne lokalne oraz [udostępniane wartości](variables.md#sharing-values-between-clips). Tworzenie scen, planowanie animacji, odczyt zasobów i importy wymagają [sceny Ebi](elements.md).

Na przykład umieść to wyrażenie we właściwości **Position**. W sekcji **Signals** ustaw **Gain** na żądaną odległość i wybierz eksport liczbowy, taki jak `wave`, dla **Level source**. Przy lokalnych wartościach domyślnych klip przesuwa się o 25 pikseli w prawo. Inne wyrażenia i sceny mogą używać `offset` jako źródła.

```ebi
sig level = reflect(0.25)
let gain = reflect(100)
export sig offset = level * gain
value + [offset, 0]
```

Aby udostępnić liczbową właściwość z klatkami kluczowymi bez jej modyfikowania, wpisz `export sig amount = value` w pierwszej linii oraz `value` w ostatniej linii.

## Wartości właściwości

* Liczby udostępniają `value` oraz `x`.
* Wektory 2D i 3D udostępniają `value` jako listę liczbową o stałym rozmiarze oraz zapewniają
  `x`, `y` i (dla 3D) `z`. Zwróć listę o tym samym rozmiarze.
* Kolory udostępniają `Color` oraz kanały `r`, `g`, `b` i `a` w zakresie `0..1`. Zwróć
  kolor Ebi, taki jak `Rgb(r, g, b, alpha=0.5)` lub `Hsv(120deg, 0.8, 1)`.
* Wartości logiczne i tekst zwracają `Bool` oraz `String`. W przypadku wyboru dyskretnego zwróć
  klucz jego opcji jako napis.

Dodaj wektor bezpośrednio do animowanej pozycji:

```ebi
value + [0, sin(t * 4) * 20]
```

## Wartości projektu i czas

* `t` to czas wyrażenia klipu (`time` i `local_t` są aliasami). Wartości te
  oraz `duration` używają dokładnego typu `Duration` z Ebi, który konwertuje się na
  sekundy przy użyciu jako `Number`.
* `fps` to efektywna liczba klatek na sekundę z użyciem dokładnego typu `Rate`; pomnożenie
  czasu trwania przez `fps` daje liczbę klatek.
* `canvas_width` i `canvas_height` zwracają wymiary płótna projektu.
  `media_width` i `media_height` (aliasy `source_width` / `source_height`)
  zwracają wymiary źródła lub w razie ich braku wymiary płótna.
* `seed` to deterministyczna liczba całkowita dla bieżącego elementu i czasu.

`frame_index(t, fps)` zwraca indeks klatki zawierającej dany czas.
`timecode(frame, fps, drop_frame=false)` formatuje nieujemną klatkę jako kod czasowy
SMPTE, a `timecode_parts` zwraca `{hours, minutes, seconds, frames}`:

```ebi
timecode(frame_index(t, fps), fps, drop_frame=true)
```

## Matematyka i dźwięk

`sin`, `cos` i `tan` przyjmują radiany lub kąt, taki jak `45deg`.
`lerp(a, b, progress)` interpoluje liczby lub pasujące listy liczbowe. `trunc`
odrzuca część ułamkową liczby.

`random()` zwraca deterministyczną próbkę z przedziału `[-1, 1)`. `shake()` generuje
gładki szum dla bieżącego czasu — przekaż bezwymiarową fazę, aby kontrolować jego szybkość,
oraz różne ziarna dla niezależnych osi:

```ebi
let phase = t * 8
value + [shake(phase, 0), shake(phase, 1)] * 12
```

`vol()` zwraca bieżącą szczytową amplitudę całego miksu dźwiękowego w zakresie `0..1`.
`vol([0, 2])` wybiera ścieżki dźwiękowe indeksowane od zera. `mouth()` i `mouth([0, 2])`
działają według tych samych zasad wyboru ścieżek; zobacz [Synchronizacja ust](lip-sync.md).

## Błędy

Gdy wyrażenie jest puste, wyłączone, zakończy się błędem lub zwróci niewłaściwy typ,
Shrimply powraca do zwykłej lub animowanej klatkami kluczowymi wartości właściwości.
