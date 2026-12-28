# CLI

[Instalator CLI aplikacji desktopowej](../editor/cli.md) dodaje zarówno `ebi`, jak i
`shrimply`. Narzędzia Ebi można uruchamiać bezpośrednio przez `ebi` albo za pomocą `shrimply ebi`.
Samodzielny plik binarny `ebi` również obsługuje te narzędzia.

```console
$ shrimply ebi check scene.ebi
$ shrimply ebi watch scene.ebi --output preview.png
$ shrimply ebi render scene.ebi --time 500ms --output frame.png
$ shrimply ebi render deck.ebi --page 2 --output slide-02.png
$ shrimply ebi pages deck.ebi --output slides/
$ shrimply ebi video scene.ebi --output animation.mp4
```

## Skrypty i sesje interaktywne

`ebi run FILE` wypisuje wartość końcowego wyrażenia lub jawnego
`return`. Punkt wejścia bez wyniku wypisuje `()`. Użyj `ebi run -` dla standardowego
wejścia lub `--json`, aby uzyskać wynik ustrukturyzowany.

```console
$ printf 'let price = 12\nprice * 3\n' | ebi run -
36
$ ebi repl
```

W wierszu poleceń Ebi wpisuj wyrażenia lub definiuj funkcje.

```ebi-repl
> let price = 12
> fn triple(value: Number): Number {
...     return value * 3
... }
> triple(price)
36
```

W REPL naciśnij Tab, aby uzupełniać nazwy Ebi, składowe i argumenty nazwane.
Używaj klawiszy strzałek do edycji wiersza lub przywoływania historii sesji. Otwarte bloki i
wywołania są kontynuowane przy znaku zachęty `...`. Ctrl-C czyści bieżące dane wejściowe, `.reset`
usuwa definicje sesji, a Ctrl-D lub `.exit` zamyka sesję.
Importy i zasoby są rozwiązywane względem bieżącego katalogu dla standardowego wejścia i REPL
oraz względem katalogu skryptu dla `ebi run FILE`. Oba podpolecenia działają również
w ramach `shrimply ebi`.

## Podpolecenia

* `lint`: analizuje składniowo i sprawdza typy pliku wejściowego oraz jego importów, zgłaszając
  statyczne ostrzeżenia wydajnościowe bez wczytywania zasobów danych ani budowania klatek.
* `check`: w pełni wylicza wartości, weryfikuje kontrakty wizualne i wymusza
  natywne sprawdzenia geometrii.
* `fmt FILE`: wypisuje kanonicznie sformatowany kod źródłowy bez jego wykonywania. Użyj
  `--check`, aby zakończyć z kodem 1, jeśli wymagane są zmiany, `--write`, aby zaktualizować plik
  atomowo w miejscu, lub `-` dla standardowego wejścia. Flagi układu: `--indent-width 2`,
  `--line-width 80`, `--tabs`. Połącz `lint`/`check --check-format`
  z `--deny-warnings`, aby wymusić formatowanie (kod `F101`).
* `duration`: oblicza dokładny czas trwania osi czasu bez renderowania. Dla jawnie
  bezterminowych animacji zgłasza `forever` (wraz ze skończonym prefiksem).
* `inspect`: eksportuje w formacie JSON zależności źródłowe, wejścia refleksyjne, rozwiązane typy
  i symbole, układ czasowy, dowody weryfikacji oraz diagnostykę.
* `render` / `pages` / `video` / `watch`: renderuj pojedynczą klatkę (`--time`, `--frame` lub numerowane od 1 `--page`), renderuj każdą stronę prezentacji do katalogu wyjściowego (`pages --output DIR`), eksportuj wideo H.264 MP4 lub obserwuj zmiany w systemie plików i automatycznie renderuj ponownie. Eksport wideo wymaga skończonego parametru `--duration` dla scen bez określonego czasu trwania.
* `profile`: mierzy czas przygotowania oraz przejścia klatek na zimno i na ciepło bez
  rasteryzacji i kodowania plików PNG.

Instalacja desktopowa wysyła klatki GPU do platformowego kodera H.264
zarówno przez `ebi video`, jak i `shrimply ebi video`. Oddzielnie zbudowany
samodzielny plik wykonywalny akceptuje `--ffmpeg PATH` i przesyła strumień RGBA do
wskazanego pliku wykonywalnego FFmpeg.

## Nadpisywanie wejść refleksyjnych

Przekazuj typowane wartości JSON do wejść `reflect(...)` za pomocą `--set`. Zapisz ten przykład jako `scene.ebi`.

```ebi
let seconds = reflect(2)
wait(seconds * 1s)
```

```console
$ shrimply ebi check scene.ebi --set scene.ebi::seconds=4
```

## Wartości domyślne, flagi i kody wyjścia

* Wartości domyślne: `1920×1080`, `30` FPS oraz `96` DPI (można nadpisać przez
  `--width`, `--height`, `--fps`, `--dpi`).
* `--progress` wypisuje postęp poszczególnych faz w formacie JSON na stderr bez zmiany
  stdout.
* `--warn-operations N` oraz `--warn-prepare-ms N` dostosowują progi ostrzeżeń
  (nie są to limity wykonania).
* Kod wyjścia: `0` oznacza sukces, `1` oznacza błędy walidacji/ewaluacji lub
  ostrzeżenia odrzucone przez `--deny-warnings`, a `2` oznacza nieprawidłowe argumenty.
