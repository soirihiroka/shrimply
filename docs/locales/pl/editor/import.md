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
komputerami). Przy zapisie Shrimply kopiuje strumienie każdego źródła MKV lub WebM tylko raz do folderu projektu bez ponownego kodowania. Gdy to możliwe, używa MP4, a dla VP8 i w razie potrzeby MKV. Brakujące media można ponownie połączyć później.

Aby wyrenderować zaimportowaną oś czasu z poziomu terminala, najpierw otwórz ją
i zapisz jako `.shrimp` w edytorze; zobacz [CLI](cli.md#render-a-project).
