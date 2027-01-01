# CLI

W wersji desktopowej wybierz **Zainstaluj** w menu **Ustawienia → Integracje → Wiersz poleceń**, aby dodać `shrimply` i `ebi` do zmiennej `PATH` (następnie otwórz ponownie terminal). Dowiązanie `ebi` uruchamia [CLI Ebi](../ebi/cli.md) przez ten sam plik wykonywalny.

## Wyszukiwanie polecenia

```console
$ shrimply --help
$ shrimply cli search "trim a clip"
$ shrimply clips trim --help
$ shrimply schema clips trim
```

Użyj `--project PATH`, aby wybrać projekt, oraz `--dry-run`, aby podejrzeć obsługiwane zmiany.

## Projekty i aktywne sesje

```console
$ shrimply project list --server http://localhost:27486 --query "Demo"
$ shrimply project sessions list
```

Oba polecenia zwracają wartość `target`, którą możesz przekazać do `--project` lub ustawić przez `SHRIMPLY_PROJECT` (lokalna ścieżka `.shrimplydb` lub `SERVER_URL#PROJECT_UUID`). Ustaw `SHRIMPLY_CLIP` na UUID klipu z `clips list`, aby uniknąć powtarzania docelowego klipu. Jawne flagi nadpisują domyślne zmienne środowiskowe.

```console
$ export SHRIMPLY_PROJECT='http://localhost:27486#PROJECT_UUID'
$ export SHRIMPLY_CLIP='CLIP_UUID'
$ shrimply clips get
```

Dla nowego projektu na komputerze wybierz nieużywaną ścieżkę bazy danych. Otwórz istniejącą migawkę `.shrimp`, aby zaimportować nową kopię. Pomiń `--destination`, aby użyć nieużywanej nazwy pliku obok migawki.

```console
$ shrimply --project demo.shrimplydb project create --name Demo
$ shrimply --project demo.shrimplydb project export --destination demo.shrimp
$ shrimply --project demo.shrimp project open --destination review.shrimplydb
$ shrimply --project review.shrimplydb project history list --grouped
$ shrimply --project review.shrimplydb project history checkout --revision 0
```

Użyj zwróconej wartości `target` jako kolejnego argumentu `--project`, aby edytować tę rewizję. Sama ścieżka bazy danych podąża za domyślną gałęzią. Projekty lokalne i współdzielone korzystają z tych samych [poleceń historii](../servers/project-server.md#cli-version-history).

## Renderowanie projektu

Renderuj projekt `.shrimplydb` bez otwierania edytora (jeśli istnieje aktywna sesja, renderowanie używa jej bieżącej migawki):

```console
$ shrimply render --project project.shrimplydb -o video.mp4
$ shrimply render --help
```

Najpierw zaimportuj [zewnętrzne osie czasu](interchange.md) i zapisz je jako `.shrimplydb` w edytorze. Źródła Blender i Manim muszą być wcześniej zatwierdzone w **Ustawienia → Zaufane źródła**.

## Testy wydajności odtwarzania

- `shrimply player performance --project project.shrimplydb` odczytuje kroczące czasy średnie/P95/P99 (w nanosekundach) z otwartej sesji edytora.
- `shrimply player benchmark --project project.shrimplydb --frames 120` mierzy wydajność samego procesu roboczego podglądu. Raportuje przepustowość, opóźnienia oraz profilowanie poszczególnych etapów. Dodaj `--replays 1`, aby wykonać pierwsze odtwarzanie i jedno powtórzenie z klatkażem projektu przed przebiegami przepustowości. Użyj `--preview-extent '[1280,720]'`, aby ustawić wymiary podglądu procesu roboczego.
- `shrimply player benchmark --project project.shrimplydb --editor --frames 120 --replays 1` otwiera osobne okno edytora, odtwarza pierwsze 120 klatek dwukrotnie, a następnie zamyka okno i raportuje wynik. Edytor używa swojego rzeczywistego rozmiaru podglądu.

Oba tryby testu wydajności odczytują zapisany projekt. Użyj `--dry-run`, aby zweryfikować żądanie bez uruchamiania odtwarzania, oraz `--if-revision REVISION`, aby wymagać konkretnej rewizji zawartości.

Pozostaw okno testu wydajności widoczne i nie zmieniaj sterowania odtwarzaniem ani rozmiaru okna. Tryb edytora wymaga lokalnej bazy danych lub projektu współdzielonego. Edytor odtwarza materiał ze swoimi zwykłymi ustawieniami dźwięku, osi czasu i podglądu. Przebieg raportuje żądane wymiary podglądu w pikselach oraz wymiary tekstury każdego wyświetlonego obrazu. Nieograniczone renderowanie podglądu ma pustą wartość rozmiaru (null).

Każdy wpis w `presentations` odpowiada jednej zaplanowanej klatce projektu. Rejestruje czasy żądania, ukończenia przez proces roboczy i prezentacji w oknie względem rozpoczęcia odtwarzania. Prezentacja oznacza, że edytor przekazał bufor okna do kompozytora. Nie mierzy to fizycznego odświeżania wyświetlacza.

- `latency_ns` mierzy czas od zaplanowanej granicy klatki na zegarze odtwarzania do prezentacji, przy czym rzeczywisty czas trwania żądania stanowi dolną granicę.
- `missed_frames` obejmuje klatki spóźnione, pominięte i niewyświetlone. `max_consecutive_misses` podaje najdłuższą serię.
- `p95_ns` ocenia cały przebieg. Brakująca prezentacja jest klasyfikowana po każdym zmierzonym opóźnieniu. Jeśli umieszcza to 95. percentyl wśród brakujących klatek, wynik wynosi null.
- `p95_delivery_interval_ns` mierzy odstępy między kolejnymi wyświetlonymi obrazami. Wiersze czasowe w `profile` obejmują tylko najnowsze próbki.
