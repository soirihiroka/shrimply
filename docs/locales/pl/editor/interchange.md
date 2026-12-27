# Wymiana osi czasu

Shrimply importuje pliki projektów i osi czasu z innych edytorów wideo oraz
eksportuje z powrotem edytowalne osie czasu bez dekodowania i ponownego
kodowania multimediów.

- **Import**: W wersji desktopowej wybierz **Otwórz projekt**, wskaż plik
  projektu lub osi czasu z innego edytora i wybierz miejsce zapisania
  przekonwertowanego projektu `.shrimplydb`. Przed dalszą pracą przejrzyj
  ostrzeżenia konwersji i porównaj oś czasu z oryginalnym montażem.
- **Eksport**: Kliknij **Eksportuj** (<kbd>Ctrl+E</kbd> / <kbd>⌘E</kbd>) i
  wybierz format osi czasu w menu **Eksportuj → Typ pliku**, aby kontynuować
  montaż w innej aplikacji. Informacje o renderowanych plikach wideo, dźwięku
  lub napisów znajdziesz w sekcji [Eksport](export.md).

## Obsługiwane edytory i formaty

Otwórz dowolną stronę edytora lub formatu, aby zobaczyć szczegółowe tabele
importu i eksportu, dokładne zasady konwersji oraz zastrzeżenia.

| Edytor lub format | Import | Eksport |
| --- | --- | --- |
| [Adobe Premiere Pro](interchange/premiere.md) | `.prproj`, FCP7 XML (`.xml`) | FCP7 XML (`.xml`) |
| [Final Cut Pro](interchange/final-cut-pro.md) | `.fcpxml`, `.fcpxmld` (`Info.fcpxml`), FCP7 XML (`.xml`) | `.fcpxml`, FCP7 XML (`.xml`) |
| [DaVinci Resolve](interchange/davinci-resolve.md) | `.drp`, `.drt`, `.otio`, `.fcpxml`, `.xml` | `.otio`, `.fcpxml`, `.xml`, `.edl` |
| [Kdenlive](interchange/kdenlive.md) | `.kdenlive` | `.kdenlive`, `.otio` |
| [VEGAS Pro](interchange/vegas.md) | `.veg` | Brak |
| [OpenTimelineIO](interchange/otio.md) | `.otio` | `.otio` |
| [CMX 3600 EDL](interchange/edl.md) | Brak | `.edl` |

Jeśli okno wyboru plików otwiera pakiet `.fcpxmld` jako folder, wybierz
znajdujący się w nim plik `Info.fcpxml`.

## Macierz funkcji importu

| Funkcja | Premiere (`.prproj`) | FCP7 XML (`.xml`) | Final Cut Pro (`.fcpxml`) | Resolve (`.drp` / `.drt`) | VEGAS (`.veg`) | Kdenlive (`.kdenlive`) | OTIO (`.otio`) |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Ścieżki, cięcia, przerwy, przycięcia | Obsługiwane | Obsługiwane | Obsługiwane | Obsługiwane | Obsługiwane | Obsługiwane | Obsługiwane |
| Włączanie ścieżek / klipów | Obsługiwane | Obsługiwane | Obsługiwane | Przybliżone | Obsługiwane | Obsługiwane | Obsługiwane |
| Alternatywne strumienie mediów | Nieimportowane | Obsługiwane | Obsługiwane | Obsługiwane | Przybliżone | Obsługiwane | Przybliżone |
| Prędkość, wstecz, stopklatka | Przybliżone | Przybliżone | Przybliżone | Nieimportowane | Przybliżone | Obsługiwane | Przybliżone |
| Przejścia cięć i zanikania | Przybliżone | Przybliżone | Przybliżone | Przybliżone | Przybliżone | Przybliżone | Przybliżone |
| Transformacja i przycinanie (z klatkami kluczowymi) | Nieimportowane | Przybliżone | Przybliżone | Nieimportowane | Nieimportowane | Przybliżone | Nieimportowane |
| Krycie i tryby mieszania | Nieimportowane | Obsługiwane | Obsługiwane | Nieimportowane | Przybliżone | Obsługiwane | Przybliżone |
| Efekty wizualne i kolor | Nieimportowane | Przybliżone | Przybliżone | Nieimportowane | Nieimportowane | Przybliżone | Nieimportowane |
| Wzmocnienie dźwięku, panorama i efekty | Nieimportowane | Przybliżone | Przybliżone | Nieimportowane | Przybliżone | Przybliżone | Przybliżone |
| Tytuły i generatory | Nieimportowane | Przybliżone | Przybliżone | Nieimportowane | Nieimportowane | Przybliżone | Nieimportowane |
| Napisy / podpisy | Nieimportowane | Nieimportowane | Przybliżone | Przybliżone | Nieimportowane | Przybliżone | Nieimportowane |
| Zagnieżdżone / zwinięte sekwencje | Nieimportowane | Przybliżone | Przybliżone | Przybliżone | Nieimportowane | Przybliżone | Przybliżone |
| Znaczniki i komentarze | Nieimportowane | Przybliżone | Przybliżone | Nieimportowane | Przybliżone | Przybliżone | Przybliżone |

## Macierz funkcji eksportu

| Funkcja | FCP7 XML (`.xml`) | Final Cut Pro (`.fcpxml`) | Kdenlive (`.kdenlive`) | OpenTimelineIO (`.otio`) | CMX 3600 EDL (`.edl`) |
| --- | --- | --- | --- | --- | --- |
| Ścieżki, cięcia, przerwy, przycięcia | Obsługiwane | Obsługiwane | Obsługiwane | Obsługiwane | Tylko jedna ścieżka wideo |
| Włączanie ścieżek / klipów | Obsługiwane | Obsługiwane | Obsługiwane | Obsługiwane | Tylko włączone klipy |
| Alternatywne strumienie mediów | Obsługiwane | Obsługiwane | Obsługiwane | Przybliżone | Nieeksportowane |
| Prędkość, wstecz, stopklatka | Obsługiwane | Obsługiwane | Obsługiwane | Obsługiwane | Prędkość do przodu (`M2`) |
| Rampy zmiennej prędkości | Nieeksportowane | Przybliżone | Nieeksportowane | Nieeksportowane | Nieeksportowane |
| Przejścia cięć i zanikania | Przybliżone | Przybliżone | Tylko zanikania na krawędziach | Przybliżone | Przenikania (`D`) |
| Transformacja i przycinanie (z klatkami kluczowymi) | Przybliżone | Przybliżone | Przybliżone | Nieeksportowane | Nieeksportowane |
| Krycie i tryby mieszania | Obsługiwane | Obsługiwane | Obsługiwane | Przybliżone | Nieeksportowane |
| Efekty wizualne i kolor | Przybliżone | Przybliżone | Przybliżone | Nieeksportowane | Nieeksportowane |
| Wzmocnienie dźwięku, panorama i efekty | Przybliżone | Przybliżone | Przybliżone | Przybliżone | Nieeksportowane |
| Tytuły i generatory | Przybliżone | Przybliżone | Przybliżone | Przybliżone | Nieeksportowane |
| Napisy / podpisy | Nieeksportowane | Przybliżone | Nieeksportowane | Nieeksportowane | Nieeksportowane |
| Zagnieżdżone / zwinięte sekwencje | Przybliżone | Przybliżone | Przybliżone | Przybliżone | Nieeksportowane |
| Znaczniki i komentarze | Przybliżone | Przybliżone | Przybliżone | Przybliżone | Przybliżone (`* LOC:`) |
| Limity klatek na sekundę | Całkowite lub NTSC | Dowolna wymierna | Dowolna wymierna | Dowolna wymierna | 23,976, 24, 25, 29,97, 30 kl./s |

<span id="media-handling-on-import"></span>

## Obsługa mediów

- **Podczas importu**: Utrzymuj powiązane media pod ścieżkami zapisanymi w
  źródłowej osi czasu (lub w tych samych folderach względnych podczas
  przenoszenia projektu między komputerami). Zapisanie przekonwertowanego
  projektu kopiuje strumienie z każdego powiązanego pliku MKV lub WebM bez
  ponownego kodowania. Shrimply używa formatu MP4, gdy może zachować wszystkie
  ścieżki, oraz MKV dla VP8 lub innych strumieni wymagających Matroski. Klipy
  współdzielące źródło korzystają z jednej kopii obok nowego pliku
  `.shrimplydb`. Brakujące media można ponownie połączyć w Shrimply.
- **Podczas eksportu**: Wyeksportowane osie czasu łączą się bezpośrednio z
  oryginalnymi lokalnymi plikami mediów, więc wyślij pliki źródłowe razem z
  wyeksportowaną osią czasu i połącz je ponownie po przeniesieniu. Media
  powiązane/osadzone muszą zostać ponownie połączone z lokalnymi plikami przed
  wyeksportowaniem osi czasu.

Aby wyrenderować zaimportowaną oś czasu z poziomu terminala, najpierw otwórz ją
i zapisz jako `.shrimplydb` w edytorze; zobacz [CLI](cli.md#render-a-project).
