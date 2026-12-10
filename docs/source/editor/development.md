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
Use `make nori-dev` to run the Nori launcher from a local debug build.

Use `nori-ui` for reusable Nori components. Its buttons take a variant, a
theme color, and optional icons. `Stack` resolves row and column layouts through
Ika. A host supplies a theme palette, input events, and a canvas through `Frame`.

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
from stdout, matched by `id`. Application logs go to stderr. Use `wait_for`
with a selector to wait for a control to appear, and `snapshot` to discover
visible controls by selector, name, or logical-pixel bounds.

```json
{"id":0,"method":"wait_for","selector":"button.project-menu","timeout_ms":15000}
{"id":1,"method":"snapshot"}
{"id":2,"method":"click","target":"button.project-menu"}
{"id":3,"method":"click","target":"dialog.preferences"}
{"id":4,"method":"click","target":"dialog.appearance"}
{"id":5,"method":"click","target":"dialog.material-expressive"}
{"id":6,"method":"click","target":"dialog.dismiss"}
{"id":7,"method":"drag","target":"inspector-divider","delta":[96,0]}
{"id":8,"method":"press","key":"F6"}
{"id":9,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":10,"method":"close"}
```

Use `move` or `click` with a selector or a coordinate pair. Use `"touch":true` with `drag` to
exercise touch gestures such as pull-to-refresh. Pass
`"secondary":true` to open a context menu, or `"clicks":2` to double-click. Use `scroll` with a target and an
`[x,y]` delta, and `type` to insert text into the active input. The
`Primary+` key modifier maps to Command on macOS and Control elsewhere.
When a text entry is available, `snapshot` includes its value and UTF-8
selection boundaries. The launcher search selector is `search.projects`.
F6 cycles visible panes, Shift+F6 reverses direction, and Primary+Tab cycles
the inspector tabs. Settings → Appearance applies changes immediately and
saves them for the next launch. The Adwaita window reads GNOME's window-button
layout on Linux and updates when the setting changes. These optional
environment values override the saved appearance at launch.

| Variable | Example | Effect |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | Selects Adwaita, Fluent, or Material Expressive. |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | Sets the primary accent and chooses a contrast-safe foreground. |
| `SHRIMPLY_NORI_MATERIAL_SEED` | `#6750a4` | Generates the Material Expressive light and dark palettes through Panko's HCT solver. |
