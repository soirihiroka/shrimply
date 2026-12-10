# Editor Development

Building Shrimply from source requires at least **70 GB** of free disk space
(**200 GB+ recommended**).

## Fedora

```console
$ git submodule update --init --recursive
$ make deps-fedora
$ make build
```

`make dev` builds and launches GTK and logs to `target/shrimply-dev.log`.
Use `make dev-nori` for the Nori editor. To open a project directly, pass `ARGS=/path/to/project.shrimp`.

## Nix

The x86_64 Linux flake requires Nix 2.27 or newer to fetch the FFmpeg
submodule. It uses the [NixOS CUDA binary cache](https://wiki.nixos.org/wiki/CUDA#Setting_up_CUDA_Binary_Cache).

```console
$ git submodule update --init --recursive
$ nix build --accept-flake-config
$ ./result/bin/shrimply
```

The package includes CUDA kernels for compute capability 8.6. For a
development shell, run `nix develop --accept-flake-config`.

## Tool overrides

- Slang downloads during the build. For a local copy, set
  `SLANG_LIBRARY_DIR` and `SLANG_INCLUDE_DIR`.
- Vulkan OBJ shaders need `spirv-opt` and `spirv-val`. Set `SPIRV_OPT`
  and `SPIRV_VAL` for tools outside `PATH`.
- `make linux-ffmpeg` builds the pinned FFmpeg from `external/ffmpeg`.

## Checks

```console
$ make check
$ make test
```

`make check` skips Python and documentation checks on macOS.

## Docker packaging

Initialize the submodules before building the experimental editor package.

```console
$ docker buildx build --target export --output type=local,dest=dist/stage .
```

## Licensing

Shrimply is licensed under the GNU General Public License, version 3 or later.
For nonfree GPU SDKs and optional camera RAW codec workers, see
[Nonfree Codecs and Licenses](integrations/nonfree-codecs.md).

## Nori desktop automation

The Nori window uses the same Rust view tree for manual interaction and
automation. Build it with `make nori-build`, then start the executable with
`SHRIMPLY_NORI_INSPECT=1` and a graphical session. To automate an editor
window, pass the project path on the command line. Launch a separate process
for each window you want to drive.

Send one JSON request per line to stdin. Read one JSON response per request
from stdout, matched by `id`. Application logs go to stderr. Call
`snapshot` to wait for the editor to load and to locate visible controls by
selector, name, or logical-pixel bounds.

```json
{"id":1,"method":"snapshot"}
{"id":2,"method":"click","target":"button.project-menu"}
{"id":3,"method":"click","target":"dialog.preferences"}
{"id":4,"method":"click","target":"dialog.material-expressive"}
{"id":5,"method":"drag","target":"inspector-divider","delta":[96,0]}
{"id":6,"method":"press","key":"F6"}
{"id":7,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":8,"method":"close"}
```

Use `move` or `click` with a selector or a coordinate pair. Pass
`"secondary":true` to open a context menu. Use `scroll` with a target and an
`[x,y]` delta, and `type` to insert text into the active input. The
`Primary+` key modifier maps to Command on macOS and Control elsewhere.
F6 cycles visible panes, Shift+F6 reverses direction, and Primary+Tab cycles
the inspector tabs. Choose a style in Appearance or set
`SHRIMPLY_NORI_THEME` when launching.
