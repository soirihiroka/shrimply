# Wykresy

Zacznij od `Axes()` dla wykresu lub `NumberPlane()` dla siatki. Te same
współrzędne pozycjonują krzywe, znaczniki, linie pomocnicze i etykiety. Te elementy wizualne są
elementami Ebi, które możesz umieszczać i animować.

```ebi-demo-open
let ax = NumberPlane(x_range=[-6, 6, 2], y_range=[-2, 2, 1])
let amplitude = reflect(1)
fn wave(x: Number, phase: Number): Number {
    return amplitude * sin(x + phase)
}
mut phase = 0
<Plot axes={ax}>
    {ax.plot(wave, parameter=phase, fill=Color("blue2"))}
    {ax.scatter([[0, wave(0, phase)]], radius=4pt, fill=Color("orange3"))}
</Plot>
animate(phase, to=TAU, duration=3s, ease="linear")
```

Zmień wartość **Amplitude**, aby zobaczyć, jak krzywa i znacznik poruszają się razem. Pobierają one
swoje współrzędne z tego samego sygnału. Przesunięcie
obiektu `Plot` przesuwa jednocześnie jego osie i wszystkie elementy podrzędne. Każdą serię można
również osadzić i animować jako niezależny element. Wykres używa
zakresu osi x, chyba że podasz mu osobny parametr `x_range`. W przypadku osi trzecia wartość
zakresu oznacza krok podziałki. W zakresie próbkowania wykresu kontroluje ona krok
próbkowania. Długości Ebi, takie jak `320pt`, określają `x_length` i `y_length`.

## Przewodniki po wykresach

- <span id="plot-functions-data-and-annotations"></span>[Funkcje i dane](charts/functions-and-data.md) omawia osie, krzywe, punkty i adnotacje.
- <span id="show-a-distribution"></span><span id="choose-a-plot"></span>[Rozkłady](charts/distributions.md) omawia histogramy, estymatory gęstości i wykresy statystyczne.
- <span id="transition-from-a-flat-plot-to-3d"></span><span id="add-a-3d-surface"></span>[Wykresy 3D](charts/3d-plots.md) omawia trajektorie 3D, powierzchnie, pola przepływu i pola wektorowe.
