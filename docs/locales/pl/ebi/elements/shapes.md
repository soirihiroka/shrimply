# Kształty i ikony

Użyj elementu `Path` do rysowania linii, łuków, okręgów i kształtów zamkniętych. Każdy segment zaczyna się w punkcie końcowym poprzedniego. Linia określa swój punkt końcowy za pomocą `to`. Łuk określa `center` i `sweep`. Odległość od bieżącego punktu do środka wyznacza promień. Kąty dodatnie biegną zgodnie z ruchem wskazówek zegara, kąty ujemne przeciwnie do ruchu wskazówek zegara, a 360 stopni tworzy pełny okrąg.

```ebi-demo-open
Path(start = [-52pt, -24pt], segments = [
    {to = [0pt, -24pt]},
    {center = [0pt, 0pt], sweep = 90deg},
    {to = [24pt, 32pt]},
], width = 6pt, cap = "round", fill = Color("blue2"))

Path(position = [95pt, 0pt], start = [24pt, 0pt],
    segments = [{center = [0pt, 0pt], sweep = 360deg}],
    closed = true, fill = Color("purple3"))
```

Otwarta ścieżka używa domyślnie obrysu o grubości 1pt. Ustaw `width`, aby go zmienić. Zamknięta ścieżka łączy pierwszy i ostatni punkt oraz wypełnia zamknięty obszar, chyba że ustawisz szerokość obrysu. Parametr `cap` przyjmuje wartości `"butt"` (domyślnie), `"round"` lub `"square"`. Parametr `join` przyjmuje wartości `"round"` (domyślnie), `"bevel"` lub `"miter"`.

Użyj [kolorów i gradientów](../types/colors.md) do wypełnienia oraz [metod animacji](../animation.md#animation-methods), aby przesuwać lub odsłaniać ścieżki. Użyj elementu `Box` dla prostokątnych elementów, które wymagają również układu lub zaokrąglonych narożników.

## Ikony

Użyj elementu `Icon`, aby rysować z dołączonego zestawu ikon. Użyj parametru `fill` lub narzędzi gradientów, aby pokolorować grafikę, w tym jej obrysy. Ikony są ścieżkami wektorowymi i skalują się wraz ze sceną.

```ebi-demo-open
<Box w-240 h-100 rounded-xl bg-dark4 flex-row items-center justify-center gap-20
    x_align={Align.Center} y_align={Align.Center}>
    <Icon name="document-open-symbolic" set="adw" w-40 fill="blue2"/>
    <Icon name="mail" set="fluent" variant="filled" w-40 fill="light1"/>
    <Icon name="star" set="material" variant="rounded" w-52 h-40
        bg-linear-to-br from-yellow1 to-orange3/>
</Box>
```

| `set` | Zestaw grafik | `variant` |
| --- | --- | --- |
| `adw` (domyślnie) | Adwaita oraz GNOME Icon Development Kit | `symbolic` |
| `fluent` | Microsoft Fluent UI System Icons | `regular` (domyślnie), `filled`, `light` |
| `material` | Google Material Symbols | `outlined` (domyślnie), `rounded`, `sharp`, `outlined-filled`, `rounded-filled`, `sharp-filled` |

Nazwy Adwaita akceptują opcjonalny przyrostek `-symbolic`. Zestawy Fluent i Material używają nazw takich jak `mail`, `arrow_left` oraz `calendar_month`. Dostępność zależy od konkretnej ikony i wariantu. Interfejs API obsługuje grafiki oparte na ścieżkach i zgłasza błąd w przypadku ikon wymagających osadzonych obrazów lub efektów SVG.

Ikona domyślnie przyjmuje rozmiar źródłowy. Ustaw `width` lub `height`, aby przeskalować ją proporcjonalnie. Jeśli ustawione są oba wymiary, grafika jest wyśrodkowywana wewnątrz ramki z zachowaniem proporcji. Ikony akceptują standardowe właściwości układu i animacji elementów, w tym krycie, obrót oraz skalę. Możesz również wywołać `Icon("search", set = "material", width = 24pt, fill = Color("blue2"))`.
