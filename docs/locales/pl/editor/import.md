# Import

W wersji desktopowej wybierz **Otwórz projekt**, wskaż plik projektu lub osi
czasu z innego edytora wideo, a następnie wybierz miejsce zapisania
przekonwertowanego projektu `.shrimp`. Przed dalszą pracą przejrzyj ostrzeżenia
konwersji i porównaj oś czasu z oryginalnym montażem.

## Obsługiwane formaty projektów i osi czasu

| Edytor lub format | Akceptowane pliki |
| --- | --- |
| [Adobe Premiere Pro](import/premiere.md) | `.prproj`, Final Cut Pro 7 XML (`.xml`) |
| [Final Cut Pro](import/final-cut-pro.md) | `.fcpxml`, `.fcpxmld` (`Info.fcpxml`), Final Cut Pro 7 XML (`.xml`) |
| [DaVinci Resolve](import/davinci-resolve.md) | `.drp`, `.drt`, `.otio`, `.fcpxml`, `.xml` |
| [VEGAS Pro](import/vegas.md) | `.veg` |
| [Kdenlive](import/kdenlive.md) | `.kdenlive` |
| [OpenTimelineIO](import/otio.md) | `.otio` |

Jeśli okno wyboru plików otwiera pakiet `.fcpxmld` jako folder, wybierz
znajdujący się w nim plik `Info.fcpxml`.

## Obsługa mediów podczas importu

Utrzymuj powiązane media pod ścieżkami zapisanymi w źródłowej osi czasu (lub
w tych samych folderach względnych podczas przenoszenia projektu między
komputerami). Zapisanie przekonwertowanego projektu bezstratnie przemuksuje
powiązane źródła MKV i WebM do formatu MP4 obok nowego pliku `.shrimp`,
współdzieląc jeden plik MP4 między klipami odwołującymi się do tego samego
źródła. Przed konwersją połącz ponownie brakujące pliki MKV lub WebM w
oryginalnym edytorze; pozostałe pliki offline zachowują swoje zapisane ścieżki,
dzięki czemu możesz ponownie połączyć je w Shrimply.

Aby wyrenderować zaimportowaną oś czasu z poziomu terminala, najpierw otwórz ją
i zapisz jako `.shrimp` w edytorze; zobacz [CLI](cli.md#render-a-project).
