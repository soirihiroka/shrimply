# Editor Development

Building Shrimply from source requires at least **70 GB** of free disk space
(**200 GB+ recommended**). Run all Rust build and check tasks through the root
`Makefile`.

## Fedora

```console
$ git submodule update --init --recursive
$ make deps-fedora
$ make build
```

`make dev` builds and launches Shrimply, logging to `target/shrimply-dev.log`.

## Nix

Requires Nix 2.27+ on x86-64 Linux and uses the
[NixOS CUDA binary cache](https://wiki.nixos.org/wiki/CUDA#Setting_up_CUDA_Binary_Cache):

```console
$ git submodule update --init --recursive
$ nix build --accept-flake-config
$ ./result/bin/shrimply
```

Run `nix develop --accept-flake-config` for an interactive development shell.

## Web build

Requires the `wasm32-unknown-unknown` target, Clang, Emscripten, Bun, `uv`, and
the `wasm-bindgen` CLI version pinned in `Cargo.lock`:

```console
$ git submodule update --init --recursive
$ make dev-nori-web
```

`make nori-web` builds the static site into `target/nori-web/site` (serve over
HTTPS or `localhost`; see [Web](web.md) for browser storage and usage), and
`make nori-web-check` checks the browser target.

## Tool overrides, checks, and Docker

- **Slang:** Downloaded automatically during build; set `SLANG_LIBRARY_DIR` and
  `SLANG_INCLUDE_DIR` to use a local installation.
- **SPIR-V tools:** Set `SPIRV_OPT` and `SPIRV_VAL` when outside `PATH`.
- **FFmpeg:** `make linux-ffmpeg` builds the pinned checkout under
  `external/ffmpeg`.

```console
$ make check
$ make test
$ docker buildx build --target export --output type=local,dest=dist/stage .
```

`make check` skips Python and documentation checks on macOS.

## Window automation and theme overrides

Launch a debug build with `SHRIMPLY_NORI_INSPECT=1` (pass a project path to open
an editor window) and send newline-delimited JSON commands on stdin (`wait_for`,
`snapshot`, `click`, `move`, `drag`, `scroll`, `press`, `type`, `screenshot`,
`close`); responses arrive on stdout matched by `id`:

```json
{"id":0,"method":"wait_for","selector":"preview","timeout_ms":15000}
{"id":1,"method":"snapshot"}
{"id":2,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":3,"method":"screenshot","crop":"preview","path":"/tmp/nori-preview.png"}
{"id":4,"method":"screenshot","crop":[16,48,280,120],"path":"/tmp/nori-detail.png"}
{"id":5,"method":"click","target":"button.project-menu"}
{"id":6,"method":"close"}
```

Wait for the `wait_for` reply before issuing commands that depend on the editor
being ready. Omit `crop` to capture the whole frame. To capture part of it,
use a node ID from `snapshot` (such as `preview`, `inspector` or `timeline`) or
its `[x, y, width, height]` bounds in logical window coordinates. Ika captures
the composited pixels, including any overlapping UI. Nori accounts for the
window inset and display scale, rounds outward to whole pixels, and clips to
the frame. The reply includes the physical pixel `origin`, `width` and `height`.
An empty or fully offscreen crop returns an error without writing a file.

| Environment variable | Example | Effect |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | Overrides window style (`liquid-glass` on macOS, `material-expressive` on Android, `adwaita` elsewhere). |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | Overrides the theme accent color (and Material Expressive seed). |

## Licensing

Shrimply is licensed under the GNU General Public License, version 3 or later.
See [Licenses](../licenses.md) for nonfree GPU SDK, camera RAW, FDK AAC, and
model weight terms.
