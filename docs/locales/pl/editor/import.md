# Import

W wersji desktopowej wybierz **Otwórz projekt** i wskaż plik projektu lub osi
czasu, a następnie wybierz miejsce zapisania przekonwertowanego projektu
`.shrimp`. Przed dalszą pracą sprawdź ostrzeżenia importu i porównaj
przekonwertowany montaż z oryginałem.

## Obsługiwane formaty projektów

| Edytor lub format | Pliki |
| --- | --- |
| [Kdenlive](import/kdenlive.md) | `.kdenlive` |
| [OpenTimelineIO](import/otio.md) | `.otio` |
| [Adobe Premiere Pro](import/premiere.md) | `.prproj`, Final Cut Pro 7 XML (`.xml`) |
| [Final Cut Pro](import/final-cut-pro.md) | `.fcpxml`, `.fcpxmld` (`Info.fcpxml`), Final Cut Pro 7 XML (`.xml`) |
| [DaVinci Resolve](import/davinci-resolve.md) | `.drp`, `.drt`, `.otio`, `.fcpxml`, `.xml` |
| Sony / MAGIX VEGAS Pro | `.veg` |

Jeśli okno wyboru plików wyświetla pakiet `.fcpxmld` jako folder, otwórz
znajdujący się w nim plik `Info.fcpxml`.

## Obsługa mediów podczas importu

Upewnij się, że powiązane media są dostępne pod ścieżkami wskazanymi w
źródłowej osi czasu. Zapisanie zaimportowanego projektu powoduje zapisanie
przemuksowanych multimediów MKV i WebM w formacie MP4 obok nowego pliku
`.shrimp`. Klipy korzystające z tego samego źródła współdzielą jeden plik MP4.
Przed importem połącz ponownie brakujące pliki MKV lub WebM. Pozostałe brakujące
pliki zachowują swoje powiązania, aby można je było ponownie połączyć w
Shrimply.

Aby wyrenderować zaimportowaną oś czasu z poziomu terminala, najpierw otwórz ją
i zapisz jako `.shrimp` w edytorze. Zobacz [CLI](cli.md#render-a-project).

## VEGAS Pro

Otwórz oryginalny plik `.veg`, zachowując względne ścieżki do multimediów. Shrimply importuje ścieżki, cięcia, punkty wejścia i wyjścia oraz grupy. Znaczniki stają się komentarzami. Sprawdź prędkość i zanikanie. Przed importem wyrenderuj w VEGAS tytuły, wygenerowane multimedia, zagnieżdżone projekty i efekty, które chcesz zachować.
