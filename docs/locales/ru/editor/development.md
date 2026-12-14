# Разработка редактора

Для сборки Shrimply из исходного кода требуется не менее **70 ГБ** свободного места на диске (**рекомендуется от 200 ГБ**). Все команды Rust выполняются через корневой `Makefile`.

## Fedora

```console
$ git submodule update --init --recursive
$ make deps-fedora
$ make build
```

`make dev` собирает и запускает Shrimply, записывая журнал в `target/shrimply-dev.log`.

## Nix

Требуется Nix 2.27+ (x86_64 Linux) с использованием [бинарного кэша NixOS CUDA](https://wiki.nixos.org/wiki/CUDA#Setting_up_CUDA_Binary_Cache):

```console
$ git submodule update --init --recursive
$ nix build --accept-flake-config
$ ./result/bin/shrimply
```

Запустите `nix develop --accept-flake-config`, чтобы войти в среду разработки.

## Веб-сборка

Требуются цель компиляции `wasm32-unknown-unknown`, Clang, Emscripten, Bun, `uv` и CLI-утилита `wasm-bindgen`, версия которой соответствует `Cargo.lock`:

```console
$ make dev-nori-web
```

`make nori-web` собирает статический сайт в `target/nori-web/site` (раздавайте его по HTTPS или через loopback в Chromium с включёнными WebGPU и File System Access). `make nori-web-check` проверяет браузерную цель сборки.

## Переопределение инструментов

- **Slang**: загружается во время сборки; задайте `SLANG_LIBRARY_DIR` и `SLANG_INCLUDE_DIR`, чтобы использовать локальную копию.
- **Инструменты SPIR-V**: задайте `SPIRV_OPT` и `SPIRV_VAL`, если они находятся вне `PATH`.
- **FFmpeg**: `make linux-ffmpeg` собирает зафиксированную версию FFmpeg из `external/ffmpeg`.

## Проверки и Docker

```console
$ make check
$ make test
$ docker buildx build --target export --output type=local,dest=dist/stage .
```

`make check` пропускает проверки Python и документации на macOS.

## Автоматизация окна и переопределение темы

Запустите отладочную сборку с `SHRIMPLY_NORI_INSPECT=1` (передайте путь к проекту, чтобы открыть окно редактора) и отправляйте разделённые символом новой строки JSON-запросы в stdin (`wait_for`, `snapshot`, `click`, `move`, `drag`, `scroll`, `press`, `type`, `screenshot`, `close`); ответы поступают в stdout с сопоставлением по `id`.

```json
{"id":0,"method":"wait_for","selector":"button.project-menu","timeout_ms":15000}
{"id":1,"method":"snapshot"}
{"id":2,"method":"click","target":"button.project-menu"}
{"id":3,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":4,"method":"close"}
```

Необязательные переменные окружения переопределяют сохранённый внешний вид при запуске:

| Переменная | Пример | Эффект |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | Переопределяет стиль окна (`liquid-glass` на macOS, `material-expressive` на Android, `adwaita` на остальных системах). |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | Переопределяет акцентный цвет темы (и базовый цвет для Material Expressive). |

## Лицензирование

Shrimply распространяется под лицензией GNU General Public License версии 3 или более поздней. Условия использования несвободных GPU SDK, форматов RAW с камер и FDK AAC приведены на странице [«Лицензии»](../licenses.md#nonfree-sdk-and-codec-terms); инструкции по настройке воркера для RAW с камер — в разделе [«Несвободные кодеки»](integrations/nonfree-codecs.md).
