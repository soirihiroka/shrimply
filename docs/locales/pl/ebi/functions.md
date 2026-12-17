# Funkcje

Nadaj funkcji typowane parametry oraz typ zwracany, a następnie wywołuj ją po nazwie lub za pomocą [składni znaczników XML](syntax.md#xml-tag-syntax).

```ebi-demo
fn double(value: Number): Number { return value * 2 }
double(21)
```

Funkcje generyczne obsługują domyślne wartości parametrów typu (`<T = Data>`) oraz ograniczenia (`<T: Numeric>`). Argumenty typu można przekazywać w kolejności deklaracji albo po nazwie, jak w `choose<Right = String>(...)`. Argumenty pozycyjne poprzedzają argumenty nazwane. Pominięty argument typu nadal może zostać wywnioskowany lub przyjąć zadeklarowaną wartość domyślną. Generyczne aliasy typów również akceptują argumenty nazwane.

## Funkcje czyste i uprawnienia

Funkcje są domyślnie czyste: mogą odczytywać swoje argumenty, niemodyfikowalne zewnętrzne wartości `let` oraz czyste funkcje pomocnicze, a także modyfikować lokalne zmienne robocze. Odczyt lub zapis zewnętrznego stanu, przyjmowanie sygnałów na żywo lub wykonywanie odczytów zewnętrznych wymaga jawnych uprawnień w deklaracji:

```ebi
let offset = 2
fn double(value: Number): Number { return value * 2 + offset }

mut count = 0
fn<ref> current_count(): Number { return count }
fn<mut, ref> increment(): Unit { count = count + 1 }
fn introduction(): Animation { return wait(2s) }
```

- `mut` zezwala na modyfikowalne parametry i obserwowalne zapisy.
- `sig` zezwala na parametry będące sygnałami na żywo oraz zwracanie sygnałów.
- `ref` zezwala na odczyt zewnętrznego stanu modyfikowalnego/sygnałowego lub zasobów zewnętrznych.

Uprawnienia są częścią typu funkcji (np. `fn (value: Number): Number` lub `fn<ref> (): Number`), a funkcja wywołująca musi zezwalać na każde uprawnienie wymagane przez wywoływane przez nią funkcje. Logiczne `assert(condition, message=...)` oraz zapytania o dane tylko do odczytu są czyste.

## Parametry i zwracane wartości sygnałowe

Zwykły parametr pobiera próbkę bieżącej wartości w momencie wywołania. Oznacz parametr i typ zwracany słowem `sig` (oraz nadaj funkcji uprawnienie `<sig>`), aby wartości pozostawały aktualizowane na żywo:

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

Parametr `sig` akceptuje również stałe. Zapisz `: sig List<Number>`, aby zwrócić listę aktualizowaną na żywo.

## Funkcje anonimowe

Funkcje anonimowe używają tej samej składni typowanych parametrów i typu zwracanego oraz przechwytują wiązania leksykalne:

```ebi-demo
let double = fn (value: Number): Number { return value * 2 }
let answers = [1, 2, 3].map(fn (value: Number): Number {
    return double(value)
})
answers
```

## Częściowa aplikacja

Przekaż jeden lub więcej nazwanych argumentów do funkcji jednoklauzulowej, pozostawiając co najmniej jeden wymagany argument wolny, aby utworzyć nową funkcję dla pozostałych parametrów. Ebi natychmiast sprawdza typy związanych argumentów. Gdy wszystkie wymagane argumenty zostaną podane, Ebi wywołuje funkcję i uzupełnia pominięte parametry opcjonalne ich wartościami domyślnymi.

```ebi-demo
fn shift(value: Number, offset: Number): Number {
    return value + offset
}

let plus_two = shift(offset = 2)
let operations = { shift = plus_two }
let values = [1, 2, 3].map(operations.shift)
values
```

Zwykłe związane argumenty są próbkowane w chwili utworzenia funkcji częściowej, natomiast związane parametry `sig` pozostają aktywne na żywo. Funkcje częściowe można przekazywać jako argumenty, zwracać, przechowywać w rekordach lub listach albo przekazywać do [Shaderów GPU](graphics/shaders.md).

## Klauzule funkcji ze strażnikami

Funkcja może deklarować wiele rozłącznych klauzul wybieranych na podstawie literałów tekstowych lub zawężeń liczbowych:

```ebi-demo
fn delay(time: "1s"): Duration { return 1s }
fn delay(time: "2s"): Duration { return 2s }

fn repetitions(count: Int < 1): Duration { return 0s }
fn repetitions(count: Int >= 1): Duration { return count * 1s }

delay("1s") + repetitions(3)
```

`Int` jest całkowitoliczbowym zawężeniem typu `Number`. Porównania wymagają zgodnych jednostek (np. `Duration <= 1s`). Dziedziny klauzul muszą być w sposób dowodliwy rozłączne — nakładające się klauzule powodują błąd kompilacji, a nie są rozstrzygane według kolejności w kodzie źródłowym.

## Dokumentacja funkcji

Umieść kolejne linie komentarzy `#` lub `##` bezpośrednio nad deklaracją funkcji, aby ją udokumentować. Serwer językowy renderuje podsumowanie w Markdown w podpowiedziach po najechaniu kursorem, autouzupełnianiu oraz pomocy do sygnatur. Użyj `@param` do opisania parametrów, `@returns` do wyniku i `@example` do przykładów:

```ebi
## Offset a position by the scene margin.
## @param position - The original horizontal position.
## @returns The position with the margin added.
fn inset(position: Length): Length { return position + 8pt }
```

Pisz osobne komentarze dokumentacyjne nad klauzulami przeciążeń, aby opisać każdą klauzulę.
