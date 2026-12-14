# Rozwój edytora

Kompilacja Shrimply ze źródeł wymaga co najmniej **70 GB** wolnego miejsca na dysku (**zalecane ponad 200 GB**). Wszystkie polecenia języka Rust są uruchamiane przez główny plik `Makefile`.

## Fedora

```console
$ git submodule update --init --recursive
$ make deps-fedora
$ make build
```

`make dev` kompiluje i uruchamia Shrimply oraz zapisuje logi do pliku `target/shrimply-dev.log`.

## Nix

Wymaga Nix 2.27+ (x86_64 Linux) i korzysta z [binarnej pamięci podręcznej NixOS CUDA](https://wiki.nixos.org/wiki/CUDA#Setting_up_CUDA_Binary_Cache):

```console
$ git submodule update --init --recursive
$ nix build --accept-flake-config
$ ./result/bin/shrimply
```

Uruchom `nix develop --accept-flake-config`, aby wejść do powłoki deweloperskiej.

## Kompilacja dla przeglądarki

Wymaga celu `wasm32-unknown-unknown`, Clang, Emscripten, Bun, `uv` oraz narzędzia CLI `wasm-bindgen` zgodnego z `Cargo.lock`:

```console
$ make dev-nori-web
```

`make nori-web` buduje statyczną witrynę do katalogu `target/nori-web/site` (udostępniaj ją przez HTTPS lub loopback w przeglądarce Chromium z włączoną obsługą WebGPU i File System Access). `make nori-web-check` sprawdza cel przeglądarkowy.

## Nadpisywanie narzędzi

- **Slang**: pobierany podczas kompilacji; ustaw `SLANG_LIBRARY_DIR` oraz `SLANG_INCLUDE_DIR`, aby użyć kopii lokalnej.
- **Narzędzia SPIR-V**: ustaw `SPIRV_OPT` oraz `SPIRV_VAL`, jeśli znajdują się poza `PATH`.
- **FFmpeg**: `make linux-ffmpeg` kompiluje przypiętą wersję FFmpeg z katalogu `external/ffmpeg`.

## Sprawdzenia i Docker

```console
$ make check
$ make test
$ docker buildx build --target export --output type=local,dest=dist/stage .
```

`make check` pomija testy Pythona i dokumentacji w systemie macOS.

## Automatyzacja okna i nadpisywanie motywu

Uruchom kompilację debugową z `SHRIMPLY_NORI_INSPECT=1` (przekaż ścieżkę projektu, aby otworzyć okno edytora) i wysyłaj na standardowe wejście (stdin) żądania JSON rozdzielone znakiem nowej linii (`wait_for`, `snapshot`, `click`, `move`, `drag`, `scroll`, `press`, `type`, `screenshot`, `close`); odpowiedzi pojawiają się na standardowym wyjściu (stdout) powiązane identyfikatorem `id`.

```json
{"id":0,"method":"wait_for","selector":"button.project-menu","timeout_ms":15000}
{"id":1,"method":"snapshot"}
{"id":2,"method":"click","target":"button.project-menu"}
{"id":3,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":4,"method":"close"}
```

Opcjonalne zmienne środowiskowe nadpisują zapisany wygląd przy uruchomieniu:

| Zmienna | Przykład | Efekt |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | Nadpisuje styl okna (`liquid-glass` w macOS, `material-expressive` w Androidzie, `adwaita` na pozostałych systemach). |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | Nadpisuje kolor akcentu motywu (oraz kolor bazowy Material Expressive). |

## Licencjonowanie

Shrimply jest objęty licencją GNU General Public License w wersji 3 lub nowszej. Warunki dotyczące niewolnych pakietów GPU SDK, formatów RAW z aparatów oraz FDK AAC znajdziesz w sekcji [Licencje](../licenses.md#nonfree-sdk-and-codec-terms); instrukcję konfiguracji procesu roboczego dla formatów RAW z aparatów znajdziesz w sekcji [Niewolne kodeki](integrations/nonfree-codecs.md).
