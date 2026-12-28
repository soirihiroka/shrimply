# Presenter

Podgląd internetowy Ebi automatycznie otwiera animacje o skończonym czasie trwania z przystankami `page()` jako prezentacje. Strzałki służą do zmiany strony, a ikona czterech rogów do włączania i wyłączania pełnego ekranu.

* Odtwarzanie rozpoczyna się po otwarciu i zatrzymuje się na pierwszym punkcie stopu `page()`.
* Klawisze <kbd>Right</kbd>, <kbd>Page Down</kbd> lub <kbd>Space</kbd> przechodzą do następnego punktu stopu.
* Klawisze <kbd>Left</kbd> lub <kbd>Page Up</kbd> cofają do poprzedniego punktu stopu (lub wracają do ostatnio osiągniętego punktu stopu podczas przejścia).
* Klawisz <kbd>F11</kbd> przełącza tryb pełnoekranowy; <kbd>Escape</kbd> zamyka tryb pełnoekranowy.

Umieść `page()` w zewnętrznej sekwencji animacji w każdym miejscu, w którym odtwarzanie ma się zatrzymać. Prezenter zatrzymuje się również na końcu każdej animacji po ostatnim wywołaniu `page()`. Zwykłe renderowanie Ebi traktuje `page()` jako element o zerowym czasie trwania. Do wstrzymań czasowych użyj `wait(duration)`. Warstwy utrzymują się pomiędzy stronami, więc przy przechodzeniu dalej ukryj lub wyanimuj wcześniejsze elementy.

```ebi-scene
scenes/presenter.ebi
```

Z poziomu CLI wyrenderuj pojedynczy slajd za pomocą `ebi render deck.ebi --page 1 --output slide.png` lub wyeksportuj wszystkie strony w jednym przebiegu za pomocą `ebi pages deck.ebi --output slides/`.
