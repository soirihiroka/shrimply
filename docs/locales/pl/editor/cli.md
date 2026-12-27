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

Oba polecenia zwracają wartość `target`, którą możesz przekazać do `--project` lub ustawić za pomocą zmiennej `SHRIMPLY_PROJECT` (lokalna ścieżka `.shrimp` lub `SERVER_URL#PROJECT_UUID`). Ustaw `SHRIMPLY_CLIP` na UUID klipu z `clips list`, aby uniknąć powtarzania docelowego klipu. Jawnie podane flagi nadpisują domyślne wartości ze zmiennych środowiskowych.

```console
$ export SHRIMPLY_PROJECT='http://localhost:27486#PROJECT_UUID'
$ export SHRIMPLY_CLIP='CLIP_UUID'
$ shrimply clips get
```

## Renderowanie projektu

Wyrenderuj projekt `.shrimp` bez otwierania edytora (jeśli istnieje aktywna sesja, renderowanie użyje jej bieżącego zrzutu):

```console
$ shrimply render --project project.shrimp -o video.mp4
$ shrimply render --help
```

Najpierw zaimportuj [zewnętrzne osie czasu](interchange.md) i zapisz je w edytorze jako `.shrimp`. Źródła Blender i Manim muszą być wcześniej zatwierdzone w sekcji **Ustawienia → Zaufane źródła**.

## Testy wydajności odtwarzania

- `shrimply player performance --project project.shrimp` odczytuje kroczące czasy średnie/P95/P99 (w nanosekundach) z otwartej sesji edytora.
- `shrimply player benchmark --project project.shrimp --frames 120` wykonuje bezgłowe przebiegi na zimno i na ciepło na natywnym procesie roboczym podglądu oraz raportuje przepustowość, opóźnienia i profilowanie poszczególnych etapów.
