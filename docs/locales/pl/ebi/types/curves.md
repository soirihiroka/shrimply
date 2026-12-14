# Krzywe

```ebi-demo-open
let route = Curve(keys=[
    Keyframe(time=0s, value=-138pt, interpolation="linear"),
    Keyframe(time=1s, value=0pt),
    Keyframe(time=2s, value=138pt),
    Keyframe(time=3s, value=-138pt)
])
mut position_x = -138pt
let track = <Box w-300 h-4 rounded-full bg-dark3 x_align={Align.Center} y_align={Align.Center}/>
let marker = <Box w-34 h-34 rounded-full fill="green3" position={[position_x,0pt]} x_align={Align.Center} y_align={Align.Center}/>
track
marker
animate(position_x, curve=route)
```

Zmień interpolację pierwszego klucza na `"hold"`. Kropka pozostaje w swojej pierwszej pozycji aż do następnego klucza. `"linear"` porusza się ze stałą prędkością, natomiast `"bezier"` płynnie łagodzi przejście przez klucze.

## Wartości z klatkami kluczowymi

`Curve<T>` odwzorowuje czas na skalar liczbowy lub listę liczbową (`List`) o stałym rozmiarze.

```ebi-signature
curve.sample(time: Duration): T
curve.at(progress: Number): T
curve.duration(): Duration
```

`sample` używa dokładnego znacznika czasu; `at` używa znormalizowanego postępu 0..1.
Wartości spoza przedziału kluczy utrzymują najbliższy punkt końcowy. Czasy ujemne
powodują błąd.

`animate` przyjmuje albo `to=` z czasem trwania, albo `curve=`. W przypadku krzywej
czas trwania domyślnie odpowiada jej ostatniemu znacznikowi czasu; jawny czas
trwania zmienia jej rozkład czasowy. Nie można łączyć `ease` z `curve`.

## Argumenty klatki kluczowej

`Keyframe(time: Duration, value: T, ...)` zwraca rekord używany w
`Curve(keys=[...])`. Wszystkie klucze muszą mieć zgodne jednostki oraz długości `List`.

| Argument | Typ / wartość domyślna | Znaczenie |
| --- | --- | --- |
| `time` | `Duration`; wymagany | Znacznik czasu; pierwszy klucz ma wartość zero, a kolejne czasy ściśle rosną. |
| `value` | Skalar liczbowy lub `List` liczbowy o stałym rozmiarze; wymagany | Wartość w kluczu. |
| `interpolation` | `"bezier"` (domyślnie), `"linear"`, `"hold"` | Sposób połączenia tego klucza z następnym. |
| `tangents` | `"auto_clamped"` (domyślnie), `"auto"`, `"manual"` | Automatyczne uchwyty z ograniczeniem lub bez ograniczenia przeregulowania, albo uchwyty ręczne. |
| `handle_in` / `handle_out` | Opcjonalnie `{time: Duration, value: T}` | Przesunięcia względem tego klucza; czas wejściowy jest niedodatni, a wyjściowy nieujemny. |

Ujawnij listę `List` kluczy, aby edytować ją w Shrimply. Krzywe dopuszczają
2–4096 kluczy, do 256 kanałów oraz 65 536 składowych klucz/kanał; skończony
czas trwania wynosi maksymalnie dwie godziny. Uchwyty muszą zachować kolejność
w obrębie każdego segmentu.

## Ścieżki geometryczne

`Curve(points=[[0,0], [10,20], [30,20]])` definiuje ścieżkę bez zegara.
`at(progress)` próbkuje odległość wzdłuż niej; `direction(progress)` zwraca jej
styczną. Animuj skalarną wartość postępu, aby kontrolować prędkość ruchu.
Czasowe `sample`, `duration` oraz `animate(curve=...)` wymagają klatek kluczowych.

Przekaż ścieżkę 2D jako cel dla `move_to`. Jej pierwszy i ostatni punkt wyznaczają
pozycję początkową i końcową elementu. Użyj dwóch współrzędnych `pt` lub dwóch
wartości procentowych dla każdego punktu, zachowując te same jednostki w całej ścieżce.

```ebi
let arc = Curve(points=[[-120pt, 80pt], [0pt, -75pt], [120pt, 80pt]])
marker.move_to(arc, duration=800ms)
```

Ścieżki geometryczne domyślnie używają liniowego przebiegu czasu i akceptują
`ease=`. Ścieżki z klatkami kluczowymi korzystają ze swoich znaczników czasu
i uchwytów łagodzenia. Ustaw `duration=`, aby zmienić ich czas trwania.
