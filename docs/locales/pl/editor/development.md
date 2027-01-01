# Rozwój edytora

Kompilacja Shrimply ze źródeł wymaga co najmniej **70 GB** wolnego miejsca na
dysku (**zalecane ponad 200 GB**). Wszystkie zadania kompilacji i weryfikacji
Rust uruchamiaj przez główny plik `Makefile`.

## Fedora

```console
$ git submodule update --init --recursive
$ make deps-fedora
$ make build
```

`make dev` kompiluje i uruchamia Shrimply, zapisując logi w
`target/shrimply-dev.log`.

## Nix

Wymaga Nix 2.27+ w systemie x86-64 Linux i korzysta z
[binarnej pamięci podręcznej NixOS CUDA](https://wiki.nixos.org/wiki/CUDA#Setting_up_CUDA_Binary_Cache):

```console
$ git submodule update --init --recursive
$ nix build --accept-flake-config
$ ./result/bin/shrimply
```

Uruchom `nix develop --accept-flake-config`, aby otworzyć interaktywną powłokę
deweloperską.

## Kompilacja dla przeglądarki

Wymaga celu `wasm32-unknown-unknown`, Clang, Emscripten, Bun, `uv` oraz wersji
CLI `wasm-bindgen` przypiętej w `Cargo.lock`:

```console
$ git submodule update --init --recursive
$ make dev-nori-web
```

`make nori-web` buduje statyczną witrynę w `target/nori-web/site` (udostępniaj
ją przez HTTPS lub `localhost`; informacje o pamięci i użyciu w przeglądarce
znajdziesz w sekcji [Web](web.md)), a `make nori-web-check` sprawdza cel
przeglądarkowy.

## Nadpisywanie narzędzi, sprawdzenia i Docker

- **Slang:** Pobierany automatycznie podczas kompilacji; ustaw
  `SLANG_LIBRARY_DIR` i `SLANG_INCLUDE_DIR`, aby użyć instalacji lokalnej.
- **Narzędzia SPIR-V:** Ustaw `SPIRV_OPT` i `SPIRV_VAL`, gdy znajdują się poza
  `PATH`.
- **FFmpeg:** `make linux-ffmpeg` kompiluje przypiętą wersję w
  `external/ffmpeg`.

```console
$ make check
$ make test
$ docker buildx build --target export --output type=local,dest=dist/stage .
```

`make check` pomija testy Pythona i dokumentacji w systemie macOS.

## Automatyzacja okna i nadpisywanie motywu

Uruchom kompilację debugową z `SHRIMPLY_NORI_INSPECT=1` (przekaż ścieżkę
projektu, aby otworzyć okno edytora) i wysyłaj polecenia JSON rozdzielone
znakiem nowej linii na stdin (`wait_for`, `snapshot`, `click`, `move`, `drag`,
`scroll`, `press`, `type`, `screenshot`, `close`); odpowiedzi pojawiają się na
stdout powiązane identyfikatorem `id`:

```json
{"id":0,"method":"wait_for","selector":"preview","timeout_ms":15000}
{"id":1,"method":"snapshot"}
{"id":2,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":3,"method":"screenshot","crop":"preview","path":"/tmp/nori-preview.png"}
{"id":4,"method":"screenshot","crop":[16,48,280,120],"path":"/tmp/nori-detail.png"}
{"id":5,"method":"click","target":"button.project-menu"}
{"id":6,"method":"close"}
```

Poczekaj na odpowiedź `wait_for` przed wydaniem poleceń zależnych od gotowości edytora. Pomiń `crop`, aby przechwycić całą klatkę. Aby przechwycić jej część, użyj ID węzła z `snapshot` (takiego jak `preview`, `inspector` lub `timeline`) albo jego granic `[x, y, width, height]` w logicznych współrzędnych okna. Ika przechwytuje skomponowane piksele, w tym nakładający się interfejs. Nori uwzględnia margines okna i skalę wyświetlania, zaokrągla na zewnątrz do pełnych pikseli i przycina do klatki. Odpowiedź zawiera fizyczne piksele `origin`, `width` oraz `height`. Puste lub całkowicie pozaekranowe przycięcie zwraca błąd bez zapisywania pliku.

| Zmienna środowiskowa | Przykład | Efekt |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | Nadpisuje styl okna (`liquid-glass` w macOS, `material-expressive` w Androidzie, `adwaita` na pozostałych systemach). |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | Nadpisuje kolor akcentu motywu (oraz kolor bazowy Material Expressive). |

## Licencjonowanie

Shrimply jest objęty licencją GNU General Public License w wersji 3 lub
nowszej. Warunki dotyczące niewolnych pakietów GPU SDK, formatów RAW z aparatów,
FDK AAC oraz wag modeli znajdziesz w sekcji [Licencje](../licenses.md).
