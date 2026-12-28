# Manim

Shrimply potrafi umieścić scenę [3b1b Manim](https://github.com/3b1b/manim) na
osi czasu. Scena renderuje się w rozmiarze płótna i liczbie klatek na sekundę
projektu, na przezroczystym tle.

Pliki Manim wymagają zatwierdzenia przed uruchomieniem. Zobacz [Zaufanie do źródeł](../integrations.md#source-trust).

Sceny Manim działają tylko w lokalnych projektach desktopowych i nie są kompatybilne ze współdzielonymi projektami [Project Server](../../servers/project-server.md) ani z [edytorem webowym](../web.md). Ponieważ Manim wykonuje kod Python bezpośrednio na lokalnych plikach i może importować sąsiednie moduły lub zewnętrzne zasoby, wyrenderuj sceny Manim do plików multimedialnych przed dodaniem ich do projektu współdzielonego.

## Tworzenie sceny

Shrimply korzysta z przypiętej wersji ManimGL. W systemie Windows i w pakiecie
Flatpak przy pierwszym otwarciu sceny Manim program Shrimply pobiera środowisko
Manim i zapisuje je w pamięci podręcznej do użytku offline. System Windows używa
`uv` ze zmiennej środowiskowej `UV` lub ze zmiennej `PATH`, jeśli jest dostępne.
W przeciwnym razie Shrimply pobiera i weryfikuje `uv.exe` oraz przechowuje go
w `%LOCALAPPDATA%\Shrimply\uv`.

Pliki scen importują `manimlib` i definiują co najmniej jedną podklasę `Scene`.

```python
from manimlib import *


class HelloShrimply(Scene):
    def construct(self):
        square = Square()
        circle = Circle()
        circle.set_fill(BLUE, opacity=0.5)

        self.play(ShowCreation(square))
        self.wait()
        self.play(ReplacementTransform(square, circle))
        self.wait()
```

Wywołania `play` i `wait` w scenie określają jej czas trwania. Shrimply
aktualizuje element na osi czasu do tego czasu trwania po załadowaniu sceny.
Scena bez żadnego wywołania `play` ani `wait` staje się pojedynczą nieruchomą klatką.

## Importowanie i edycja sceny

Zaimportuj plik `.py` na ścieżkę wideo za pomocą opcji **Importuj media…** lub
przeciągnij go na oś czasu. Zaznacz element, aby otworzyć jego kontrolki Manim w inspektorze.

Jeśli plik definiuje wiele klas scen, wybierz jedną z nich za pomocą kontrolki
**Scena**. Zmiana sceny czyści wartości parametrów z poprzednio wybranej sceny.
Opcja **Anty-aliasing** wygładza krawędzie i trwa dłużej.

Po edycji kodu źródłowego Pythona kliknij przycisk przeładowania w inspektorze Manim,
aby przebudować scenę oraz odświeżyć listę scen i parametry. Błędy Pythona
pojawiają się w tym samym inspektorze.

## Udostępnianie parametrów w inspektorze

`shrimply_manim` zamienia wartości w Pythonie w kontrolki inspektora. Każde
wywołanie zwraca wartość ustawioną w Shrimply lub wartość domyślną, jeśli nie
została ustawiona. Shrimply udostępnia `shrimply_manim` podczas ładowania sceny.
Nie jest to część oryginalnego projektu Manim.

Wywołuj te funkcje wewnątrz `construct`, aby każda scena udostępniała tylko własne
kontrolki:

```python
from fractions import Fraction

from manimlib import *
from shrimply_manim import use_color, use_fraction, use_float, use_option


class ReflectedScene(Scene):
    def construct(self):
        radius = use_float(
            1.0,
            min=0.25,
            max=3.0,
            step=0.25,
            key="radius",
            label="Radius",
        )
        color = use_color("blue3", key="color", label="Color")
        entrance = use_option(
            ["Draw", "Fade"],
            key="entrance",
            label="Entrance",
        )
        hold = use_fraction(
            Fraction(1, 2),
            key="hold",
            label="Hold time",
        )

        circle = Circle(radius=radius)
        circle.set_fill(color, opacity=0.5)
        if entrance == "Draw":
            self.play(ShowCreation(circle))
        else:
            self.play(FadeIn(circle))
        self.wait(hold)
```

### Dostępne kontrolki

| Funkcja | Kontrolka w inspektorze | Przydatne opcje |
| --- | --- | --- |
| `use_int(default=0)` | Pole liczby całkowitej | `min`, `max` oraz dodatni `step` |
| `use_float(default=0.0)` | Pole liczby dziesiętnej | `min`, `max` oraz dodatni `step` |
| `use_fraction(default=Fraction(0))` | Pole dokładnej liczby dziesiętnej | Używaj do czasów trwania i innych wartości, które powinny pozostać dokładne |
| `use_color(default="blue3")` | Próbnik koloru | Wartość `#RRGGBB` lub kolor Adwaita od `blue1` do `blue5`, a także analogicznie dla green, yellow, orange, red, purple, brown, light i dark |
| `use_option(options, default=None)` | Menu wyboru | Niepusta sekwencja unikalnych ciągów znaków; pierwszy jest domyślny, gdy pominięto `default` |
| `use_bool(default=False)` | Przełącznik | `True` lub `False` |
| `use_string(default="")` | Jednowierszowe pole tekstowe | Dowolny ciąg znaków |

Każda funkcja przyjmuje również argumenty przekazywane wyłącznie po nazwie: `key` i `label`.
`label` to nazwa wyświetlana w inspektorze. `key` to stały identyfikator
używany do zapisywania wartości w projekcie.

### Wytyczne dotyczące parametrów

* Nadaj każdemu parametrowi jawny, unikalny klucz `key`. Wygenerowany klucz zależy
  od kolejności wywołań, więc dodanie lub przesunięcie parametru może przypisać
  zapisaną wartość do niewłaściwej kontrolki.
* Zachowuj wywołania bezwarunkowe i w stałej kolejności, aby układ inspektora
  nie zmieniał się po modyfikacji innego parametru.
* Traktuj typ klucza jako stały. Jeśli typ się zmieni, wybierz nowy klucz lub
  zresetuj parametr w inspektorze.
* Parametr w zakresie modułu, w tym w module pokrewnym importowanym przez scenę,
  pojawia się w każdej scenie w pliku. Wartości specyficzne dla danej sceny
  powinny znajdować się w `construct`.
