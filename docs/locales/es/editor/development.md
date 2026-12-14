# Desarrollo del editor

Compilar Shrimply desde el código fuente requiere al menos **70 GB** de espacio libre en disco (**se recomiendan 200 GB o más**). Todos los comandos de Rust se ejecutan a través del `Makefile` raíz.

## Fedora

```console
$ git submodule update --init --recursive
$ make deps-fedora
$ make build
```

`make dev` compila y abre Shrimply y registra la salida en `target/shrimply-dev.log`.

## Nix

Requiere Nix 2.27+ (Linux x86_64) y usa la [caché binaria de CUDA para NixOS](https://wiki.nixos.org/wiki/CUDA#Setting_up_CUDA_Binary_Cache):

```console
$ git submodule update --init --recursive
$ nix build --accept-flake-config
$ ./result/bin/shrimply
```

Ejecuta `nix develop --accept-flake-config` para abrir un shell de desarrollo.

## Compilación web

Requiere el destino `wasm32-unknown-unknown`, Clang, Emscripten, Bun, `uv` y una CLI de `wasm-bindgen` que coincida con `Cargo.lock`:

```console
$ make dev-nori-web
```

`make nori-web` compila el sitio estático en `target/nori-web/site` (sírvelo por HTTPS o bucle local en Chromium con WebGPU y File System Access habilitados). `make nori-web-check` comprueba el destino de navegador.

## Anulación de herramientas

- **Slang**: se descarga durante la compilación; establece `SLANG_LIBRARY_DIR` y `SLANG_INCLUDE_DIR` para usar una copia local.
- **Herramientas SPIR-V**: establece `SPIRV_OPT` y `SPIRV_VAL` si están fuera de `PATH`.
- **FFmpeg**: `make linux-ffmpeg` compila la versión fijada de FFmpeg desde `external/ffmpeg`.

## Comprobaciones y Docker

```console
$ make check
$ make test
$ docker buildx build --target export --output type=local,dest=dist/stage .
```

`make check` omite las comprobaciones de Python y de documentación en macOS.

## Automatización de ventanas y anulación de temas

Ejecuta una compilación de depuración con `SHRIMPLY_NORI_INSPECT=1` (pasa una ruta de proyecto para abrir una ventana del editor) y envía solicitudes JSON delimitadas por saltos de línea en la entrada estándar (`wait_for`, `snapshot`, `click`, `move`, `drag`, `scroll`, `press`, `type`, `screenshot`, `close`); las respuestas llegan por la salida estándar emparejadas por `id`.

```json
{"id":0,"method":"wait_for","selector":"button.project-menu","timeout_ms":15000}
{"id":1,"method":"snapshot"}
{"id":2,"method":"click","target":"button.project-menu"}
{"id":3,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":4,"method":"close"}
```

Las variables de entorno opcionales anulan la apariencia guardada al iniciar:

| Variable | Ejemplo | Efecto |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | Anula el estilo de ventana (`liquid-glass` en macOS, `material-expressive` en Android, `adwaita` en el resto). |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | Anula el color de acento del tema (y la semilla de Material Expressive). |

## Licencias

Shrimply está licenciado bajo la GNU General Public License, versión 3 o posterior. Para los términos de SDK de GPU privativos, RAW de cámara y FDK AAC, consulta [Licencias](../licenses.md#nonfree-sdk-and-codec-terms); para la configuración del trabajador de RAW de cámara, consulta [Códecs no libres](integrations/nonfree-codecs.md).
