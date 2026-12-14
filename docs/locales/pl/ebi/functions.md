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

Zwykłe związane argumenty są próbkowane w chwili utworzenia funkcji częściowej, natomiast związane parametry `sig` pozostają aktywne na żywo. Funkcje częściowe można przekazywać jako argumenty, zwracać, przechowywać w rekordach lub listach albo przekazywać do [funkcji GPU](#gpu-functions).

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

## Funkcje GPU

Funkcja Ebi przyjmująca `ctx: ShaderContext` i zwracająca `Color` może być wykonywana na GPU dla każdego teksela za pomocą `ShaderTexture` lub `Material.shader`. Użyj [częściowej aplikacji](#partial-application), aby powiązać uniformy oraz parametry `sig` na żywo po nazwie:

```ebi-demo-open
fn<sig> rings(ctx: ShaderContext, sig phase: Number, shadow: Color, tint: Color): Color {
    let x = ctx.aspect * (2 * ctx.u - 1) - 0.26 * cos(phase)
    let y = 2 * ctx.v - 1 - 0.26 * sin(phase)
    let distance = hypot(x, y)
    let wave = 0.5 + 0.5 * cos(20 * distance - 3 * phase)
    let glow = wave * wave / (1 + 1.15 * distance * distance)
    return Rgb(
        lerp(shadow.to_rgb().red, tint.to_rgb().red, glow),
        lerp(shadow.to_rgb().green, tint.to_rgb().green, glow),
        lerp(shadow.to_rgb().blue, tint.to_rgb().blue, glow),
    )
}

fn<sig> plasma(ctx: ShaderContext, sig phase: Number): Color {
    let x = ctx.aspect * (2 * ctx.u - 1)
    let y = 2 * ctx.v - 1
    let flow_x = x + 0.38 * sin(2 * y + 0.95 * cos(3 * x + phase))
    let flow_y = y + 0.33 * cos(2.4 * x - 0.95 * sin(3 * y - phase))
    let current = sin(3.8 * flow_x + 2.6 * flow_y + 1.4 * sin(2.7 * flow_y - phase))
    let shear = cos(1.7 * flow_x - 4.6 * flow_y + 1.2 * sin(2.1 * flow_x + phase))
    let seam = sin(4.5 * flow_y + 2.4 * flow_x + 1.6 * current)
    let glow = 0.5 + 0.24 * current + 0.18 * shear + 0.08 * seam
    let rim = 1 - abs(seam)
    let hue = TAU * (0.56 + 0.89 * glow - 0.21 * shear)
    let highlight = glow * glow * (0.6 * glow + 0.18 * rim * rim)
    let chroma = 0.5 * glow * (1 - highlight)
    return Rgb(
        highlight + chroma * (1 + cos(hue)),
        highlight + chroma * (1 + cos(hue - TAU / 3)),
        highlight + chroma * (1 + cos(hue + TAU / 3)),
    )
}

mut progress = 0
sig phase = TAU * progress
let ripple_shader = rings(phase = phase, shadow = Color("dark4"), tint = Color("blue1"))
let plasma_shader = plasma(phase = phase)

<Box w-full h-full p-14 gap-10 flex-row fill="#11141D">
    <Box flex-1 h-full p-8 rounded-lg fill="#202638">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader = ripple_shader)}/>
    </Box>
    <Box flex-1 h-full p-8 rounded-lg fill="#302331">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader = plasma_shader)}/>
    </Box>
</Box>
animate(progress, to = 1, duration = 6s, ease = "linear")
```

### `ShaderContext` i obsługiwany podzbiór

- `ctx.u`, `ctx.v` oraz `ctx.uv` zwracają znormalizowane współrzędne liczone od lewego górnego rogu.
- `ctx.resolution` zwraca rozmiar tekstury w pikselach, `ctx.aspect` to szerokość podzielona przez wysokość, a `ctx.dpi` podaje DPI widoku.
- Związane argumenty są nadal sprawdzane pod kątem typów; związane parametry `sig` są próbkowane w każdej klatce i automatycznie aktualizują teksturę GPU.
- Pomiń `size` w `ShaderTexture`, aby dopasować rozmiar do wymiarów pikselowych klatki `Image`, lub przekaż `size`, aby uzyskać [teksturę](types/textures.md) o stałej rozdzielczości.
- Obsługiwane typy związanych danych wejściowych: bezwymiarowy `Number`, `Bool`, `Color` oraz listy liczbowe o stałym rozmiarze.
- Obsługiwane konstrukcje ciała funkcji: arytmetyka, porównania, `let`, `if`, `return`, indeksowanie list stałymi, `Rgb`, literały `Color`, odczyty kanałów RGB, obsługiwane funkcje matematyczne oraz bezpośrednie wywołania czystych funkcji pomocniczych. Obliczenia na GPU używają 32-bitowych liczb zmiennoprzecinkowych; należy zwracać znormalizowane, skończone kanały kolorów.

### Matematyka na CPU i GPU

Zwykły kod Ebi oraz shadery tekstur, materiałów, wierzchołków i fragmentów współdzielą operacje skalarne i wektorowe. Operacje skalarne obejmują `fract`, `lerp`, `smoothstep`, `clamp` oraz funkcje trygonometryczne. Operacje wektorowe obejmują `dot`, `norm`, `normalize` i `cross`. Dla wektorów shaderowych używaj list o stałej długości od dwóch do czterech liczb, a dla `cross` — trzech liczb. Normalizacja wektora zerowego zwraca zero.

Obie funkcje szumu gradientowego przyjmują dwuelementową listę `List<Number, 2>` i zwracają `[value, dx, dy]`, gdzie `dx` i `dy` to analityczne pochodne cząstkowe względem współrzędnych wejściowych. Można ich używać w zwykłym kodzie Ebi oraz w shaderach wierzchołków i fragmentów siatek.

| Funkcja | Siatka i interpolacja |
| --- | --- |
| `perlin_noise([x, y])` | Ulepszony szum Perlina z interpolacją piątego stopnia na siatce kwadratowej. |
| `simplex_noise([x, y])` | Gradientowy szum sympleksowy z zanikiem radialnym na siatce trójkątnej. |

### Eksport WGSL

`shader_wgsl(shader = ripple_shader)` zwraca wygenerowany kod źródłowy shaderów obliczeniowych WGSL bez uruchamiania przebiegu na GPU. Host WebGPU wiąże teksturę storage RGBA8 w grupie 0 pod powiązaniem 0 i uruchamia ją w grupach roboczych 8×8. Powiązanie 1 to spakowany bufor 32-bitowych liczb zmiennoprzecinkowych tylko do odczytu, zaczynający się od DPI, po którym następują związane argumenty pod przesunięciami wskazanymi w wygenerowanym kodzie źródłowym (`Bool` używa 0/1; `Color` używa niespremultiplikowanych kanałów sRGBA).
