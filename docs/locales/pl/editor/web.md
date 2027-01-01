# Web (Eksperymentalny)

Edytor webowy ma charakter eksperymentalny i nie jest zalecany do rzeczywistej pracy. Do prawdziwych projektów użyj natywnej kompilacji.

## Wymagania

- Przeglądarka komputerowa z włączoną obsługą WebGPU, WebCodecs i akceleracji sprzętowej (np. Chrome lub Edge).

## Otwieranie w przeglądarce

Otwórz [shrimply.pages.dev/editor](https://shrimply.pages.dev/editor/) (Tumbleweed) lub [dev.shrimply.pages.dev/editor](https://dev.shrimply.pages.dev/editor/) (Dev), aby wypróbować Shrimply w przeglądarce bez instalowania czegokolwiek.

Aby preferować dedykowaną lub zintegrowaną kartę GPU w systemie z wieloma GPU, otwórz **Ustawienia → Wydajność**, zmień preferencję zasilania WebGPU (Wysoka wydajność, Domyślne przeglądarki lub Niskie zużycie energii) i odśwież kartę.

## Zapisywanie projektów

- **Ta przeglądarka** (domyślnie) przechowuje projekty w bieżącym profilu przeglądarki, dzięki czemu możesz je ponownie otworzyć przy kolejnych wizytach. Wyczyszczenie danych witryny usuwa projekty zapisane w przeglądarce.
- **Plik lokalny** odczytuje i zapisuje plik `.shrimp` na dysku w przeglądarkach obsługujących natywny dostęp do plików.
- **Serwer projektów** otwiera współdzielone projekty po połączeniu z [Serwerem projektów](../servers/project-server.md) w **Ustawienia → Serwery → Serwery projektów**.

Wybierz **Zapisz jako**, aby pobrać kopię zapasową `.shrimp` na dysk, i zachowaj źródłowe pliki multimedialne, aby móc je ponownie połączyć w przypadku zmiany przeglądarki lub komputera.

## Funkcje dostępne tylko w wersji desktopowej

- Narzędzia procesów zewnętrznych ([Blender](integrations/blender.md), [Manim](integrations/manim.md), [Niewolne kodeki](integrations/nonfree-codecs.md), [GitHub Copilot](integrations/copilot.md), [CLI](cli.md) oraz **Usuń ciszę**) wymagają instalacji desktopowej.
- Przeglądarkowe enkodery wideo WebCodecs nie eksportują przezroczystych ścieżek wideo (użyj GIF lub APNG dla przezroczystości albo wyeksportuj w wersji desktopowej).
