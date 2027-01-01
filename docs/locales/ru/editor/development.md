# Разработка редактора

Для сборки Shrimply из исходного кода требуется не менее **70 ГБ** свободного
места на диске (**рекомендуется от 200 ГБ**). Выполняйте все задачи сборки и
проверки Rust через корневой `Makefile`.

## Fedora

```console
$ git submodule update --init --recursive
$ make deps-fedora
$ make build
```

`make dev` собирает и запускает Shrimply, записывая журнал в
`target/shrimply-dev.log`.

## Nix

Требуется Nix 2.27+ на x86-64 Linux с использованием
[бинарного кэша NixOS CUDA](https://wiki.nixos.org/wiki/CUDA#Setting_up_CUDA_Binary_Cache):

```console
$ git submodule update --init --recursive
$ nix build --accept-flake-config
$ ./result/bin/shrimply
```

Запустите `nix develop --accept-flake-config`, чтобы открыть интерактивную
оболочку разработки.

## Веб-сборка

Требуются цель `wasm32-unknown-unknown`, Clang, Emscripten, Bun, `uv` и версия
CLI `wasm-bindgen`, зафиксированная в `Cargo.lock`:

```console
$ git submodule update --init --recursive
$ make dev-nori-web
```

`make nori-web` собирает статический сайт в `target/nori-web/site` (раздавайте
по HTTPS или на `localhost`; о хранилище и работе в браузере см. [Веб](web.md)),
а `make nori-web-check` проверяет браузерную цель.

## Переопределение инструментов, проверки и Docker

- **Slang:** Загружается автоматически при сборке; задайте `SLANG_LIBRARY_DIR` и
  `SLANG_INCLUDE_DIR`, чтобы использовать локальную установку.
- **Инструменты SPIR-V:** Задайте `SPIRV_OPT` и `SPIRV_VAL`, если они находятся
  вне `PATH`.
- **FFmpeg:** `make linux-ffmpeg` собирает зафиксированную ревизию в
  `external/ffmpeg`.

```console
$ make check
$ make test
$ docker buildx build --target export --output type=local,dest=dist/stage .
```

`make check` пропускает проверки Python и документации на macOS.

## Автоматизация окна и переопределение темы

Запустите отладочную сборку с `SHRIMPLY_NORI_INSPECT=1` (передайте путь к
проекту, чтобы открыть окно редактора) и отправляйте разделённые переводами
строк JSON-команды на stdin (`wait_for`, `snapshot`, `click`, `move`, `drag`,
`scroll`, `press`, `type`, `screenshot`, `close`); ответы поступают на stdout с
сопоставлением по `id`:

```json
{"id":0,"method":"wait_for","selector":"preview","timeout_ms":15000}
{"id":1,"method":"snapshot"}
{"id":2,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":3,"method":"screenshot","crop":"preview","path":"/tmp/nori-preview.png"}
{"id":4,"method":"screenshot","crop":[16,48,280,120],"path":"/tmp/nori-detail.png"}
{"id":5,"method":"click","target":"button.project-menu"}
{"id":6,"method":"close"}
```

Дождитесь ответа `wait_for`, прежде чем отправлять команды, требующие готовности редактора. Не указывайте `crop`, чтобы захватить весь кадр. Чтобы захватить его часть, используйте ID узла из `snapshot` (например, `preview`, `inspector` или `timeline`) или его границы `[x, y, width, height]` в логических координатах окна. Ika захватывает скомпонованные пиксели, включая любой перекрывающийся интерфейс. Nori учитывает отступы окна и масштаб дисплея, округляет наружу до целых пикселей и обрезает по кадру. Ответ содержит физические пиксели `origin`, `width` и `height`. Пустая или полностью находящаяся за пределами экрана область обрезки возвращает ошибку без записи файла.

| Переменная окружения | Пример | Эффект |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | Переопределяет стиль окна (`liquid-glass` на macOS, `material-expressive` на Android, `adwaita` на остальных системах). |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | Переопределяет акцентный цвет темы (и базовый цвет для Material Expressive). |

## Лицензирование

Shrimply распространяется под лицензией GNU General Public License версии 3 или
более поздней. Условия использования несвободных GPU SDK, форматов RAW с камер,
FDK AAC и весов моделей см. в разделе [Лицензии](../licenses.md).
