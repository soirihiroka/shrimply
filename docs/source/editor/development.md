# Editor Development

Building Shrimply from source requires at least **70 GB** of free disk space (**200 GB+ recommended**). All Rust commands run through the root `Makefile`.

## Fedora

```console
$ git submodule update --init --recursive
$ make deps-fedora
$ make build
```

`make dev` builds and launches Shrimply and logs to `target/shrimply-dev.log`.

## Nix

Requires Nix 2.27+ (x86_64 Linux) and uses the [NixOS CUDA binary cache](https://wiki.nixos.org/wiki/CUDA#Setting_up_CUDA_Binary_Cache):

```console
$ git submodule update --init --recursive
$ nix build --accept-flake-config
$ ./result/bin/shrimply
```

Run `nix develop --accept-flake-config` for a development shell.

## Web build

Requires the `wasm32-unknown-unknown` target, Clang, Emscripten, Bun, `uv`, and a `wasm-bindgen` CLI matching `Cargo.lock`:

```console
$ git submodule update --init --recursive
$ make dev-nori-web
```

`make nori-web` builds the static site into `target/nori-web/site`. Serve it over HTTPS or localhost and open it in a WebGPU-enabled browser. `make nori-web-check` checks the browser target.

The player uses WebCodecs and a dedicated FFmpeg WASM module for demuxing and fallback decoding. Export loads a separate FFmpeg worker on demand. The web and Android builds share pinned codec checkouts under `external/`. The web build also uses libaom. Both verify the LAME release archive against its SHA-256.

In **Settings → Performance**, choose a WebGPU power preference and reload to apply it. The browser selects the adapter. The export dialog lists supported WebCodecs encoders alongside the CPU encoders and checks the requested resolution and frame rate before encoding.

New projects default to **This browser**, which uses the origin private file system and IndexedDB. Reopen them from the same site and browser profile. Clearing site data removes these projects. Browsers with a native save picker also offer **Local file**. Use **Save As** to save a `.shrimp` copy to disk. Keep the source media alongside your backup so you can relink it if needed.

## Tool overrides

- **Slang**: downloaded during build; set `SLANG_LIBRARY_DIR` and `SLANG_INCLUDE_DIR` to use a local copy.
- **SPIR-V tools**: set `SPIRV_OPT` and `SPIRV_VAL` if outside `PATH`.
- **FFmpeg**: `make linux-ffmpeg` builds the pinned FFmpeg from `external/ffmpeg`.

## Checks and Docker

```console
$ make check
$ make test
$ docker buildx build --target export --output type=local,dest=dist/stage .
```

`make check` skips Python and documentation checks on macOS.

## Window automation and theme overrides

Run a debug build with `SHRIMPLY_NORI_INSPECT=1` (pass a project path to open an editor window) and send newline-delimited JSON requests on stdin (`wait_for`, `snapshot`, `click`, `move`, `drag`, `scroll`, `press`, `type`, `screenshot`, `close`); responses arrive on stdout matched by `id`.

```json
{"id":0,"method":"wait_for","selector":"button.project-menu","timeout_ms":15000}
{"id":1,"method":"snapshot"}
{"id":2,"method":"click","target":"button.project-menu"}
{"id":3,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":4,"method":"close"}
```

Optional environment variables override saved appearance at launch:

| Variable | Example | Effect |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | Overrides window style (`liquid-glass` on macOS, `material-expressive` on Android, `adwaita` elsewhere). |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | Overrides the theme accent color (and Material Expressive seed). |

## Licensing

Shrimply is licensed under the GNU General Public License, version 3 or later. For nonfree GPU SDK, camera RAW, and FDK AAC terms, see [Licenses](../licenses.md#nonfree-sdk-and-codec-terms); for camera RAW worker setup, see [Nonfree Codecs](integrations/nonfree-codecs.md).
