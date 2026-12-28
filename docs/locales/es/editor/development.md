# Desarrollo del editor

Compilar Shrimply desde el código fuente requiere al menos **70 GB** de espacio
libre en disco (**se recomiendan 200 GB o más**). Ejecuta todas las tareas de
compilación y comprobación de Rust a través del `Makefile` raíz.

## Fedora

```console
$ git submodule update --init --recursive
$ make deps-fedora
$ make build
```

`make dev` compila y abre Shrimply, registrando la salida en
`target/shrimply-dev.log`.

## Nix

Requiere Nix 2.27+ en Linux x86-64 y usa la
[caché binaria de CUDA para NixOS](https://wiki.nixos.org/wiki/CUDA#Setting_up_CUDA_Binary_Cache):

```console
$ git submodule update --init --recursive
$ nix build --accept-flake-config
$ ./result/bin/shrimply
```

Ejecuta `nix develop --accept-flake-config` para abrir un shell de desarrollo
interactivo.

## Compilación web

Requiere el destino `wasm32-unknown-unknown`, Clang, Emscripten, Bun, `uv` y la
versión de la CLI de `wasm-bindgen` fijada en `Cargo.lock`:

```console
$ git submodule update --init --recursive
$ make dev-nori-web
```

`make nori-web` compila el sitio estático en `target/nori-web/site` (sírvelo por
HTTPS o `localhost`; consulta [Web](web.md) para el almacenamiento y uso en el
navegador), y `make nori-web-check` comprueba el destino de navegador.

## Anulación de herramientas, comprobaciones y Docker

- **Slang:** Se descarga automáticamente durante la compilación; establece
  `SLANG_LIBRARY_DIR` y `SLANG_INCLUDE_DIR` para usar una instalación local.
- **Herramientas SPIR-V:** Establece `SPIRV_OPT` y `SPIRV_VAL` cuando estén fuera
  de `PATH`.
- **FFmpeg:** `make linux-ffmpeg` compila la revisión fijada bajo
  `external/ffmpeg`.

```console
$ make check
$ make test
$ docker buildx build --target export --output type=local,dest=dist/stage .
```

`make check` omite las comprobaciones de Python y de documentación en macOS.

## Automatización de ventanas y anulación de temas

Inicia una compilación de depuración con `SHRIMPLY_NORI_INSPECT=1` (pasa una ruta
de proyecto para abrir una ventana del editor) y envía comandos JSON delimitados
por saltos de línea por stdin (`wait_for`, `snapshot`, `click`, `move`, `drag`,
`scroll`, `press`, `type`, `screenshot`, `close`); las respuestas llegan por
stdout emparejadas por `id`:

```json
{"id":0,"method":"wait_for","selector":"preview","timeout_ms":15000}
{"id":1,"method":"snapshot"}
{"id":2,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":3,"method":"screenshot","crop":"preview","path":"/tmp/nori-preview.png"}
{"id":4,"method":"screenshot","crop":[16,48,280,120],"path":"/tmp/nori-detail.png"}
{"id":5,"method":"click","target":"button.project-menu"}
{"id":6,"method":"close"}
```

Espera la respuesta de `wait_for` antes de emitir comandos que dependan de que el editor esté listo. Omite `crop` para capturar el fotograma completo. Para capturar una parte, usa un ID de nodo de `snapshot` (como `preview`, `inspector` o `timeline`) o sus límites `[x, y, width, height]` en coordenadas lógicas de ventana. Ika captura los píxeles compuestos, incluida cualquier interfaz superpuesta. Nori tiene en cuenta el margen de la ventana y la escala de pantalla, redondea hacia afuera a píxeles enteros y recorta al fotograma. La respuesta incluye `origin`, `width` y `height` en píxeles físicos. Un recorte vacío o completamente fuera de pantalla devuelve un error sin escribir ningún archivo.

| Variable de entorno | Ejemplo | Efecto |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | Anula el estilo de la ventana (`liquid-glass` en macOS, `material-expressive` en Android, `adwaita` en los demás sistemas). |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | Anula el color de acento del tema (y la semilla de Material Expressive). |

## Licencias

Shrimply está licenciado bajo la GNU General Public License, versión 3 o
posterior. Consulta [Licencias](../licenses.md) para los términos de los SDK de
GPU no libres, RAW de cámara, FDK AAC y pesos de modelos.
