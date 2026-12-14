# Ebi Presenter

Otwórz skończoną prezentację slajdów 2D bezpośrednio za pomocą `ebi-presenter deck.ebi`.

* Odtwarzanie rozpoczyna się po otwarciu i zatrzymuje się na pierwszym punkcie stopu `page()`.
* Klawisze <kbd>Right</kbd>, <kbd>Page Down</kbd> lub <kbd>Space</kbd> przechodzą do następnego punktu stopu.
* Klawisze <kbd>Left</kbd> lub <kbd>Page Up</kbd> cofają do poprzedniego punktu stopu (lub wracają do ostatnio osiągniętego punktu stopu podczas przejścia).
* Klawisz <kbd>F11</kbd> przełącza tryb pełnoekranowy; <kbd>Escape</kbd> zamyka tryb pełnoekranowy.

Umieść `page()` w zewnętrznej sekwencji animacji w każdym miejscu, w którym odtwarzanie ma się zatrzymać. Prezenter zatrzymuje się również na końcu każdej animacji po ostatnim wywołaniu `page()`. Zwykłe renderowanie Ebi traktuje `page()` jako element o zerowym czasie trwania. Do wstrzymań czasowych użyj `wait(duration)`. Warstwy utrzymują się pomiędzy stronami, więc przy przechodzeniu dalej ukryj lub wyanimuj wcześniejsze elementy.

```ebi
let first = <Text font_size={64pt}>First page</Text>
first
page()
first.shift([-120%, 0%], duration=0s)
let second = <Text font_size={64pt}>Second page</Text>
second
page()
second.shift([-120%, 0%], duration=300ms)
let third = <Text font_size={64pt}>Third page</Text>
third
page()
```

## Archiwa wydań

Tagi zaczynające się od `ebi-presenter-v` publikują archiwa wydań w GitHub Releases:

* **Linux (x86_64)** jest przeznaczony dla systemu Ubuntu 26.04 z Vulkan oraz Wayland lub X11.
* **macOS (Apple Silicon)**: zawiera natywne biblioteki w katalogu `lib/`; pozostaw ten katalog obok pliku wykonywalnego.
