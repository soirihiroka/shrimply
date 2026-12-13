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

## Nori in the browser

Use `make dev-nori-web` to run the same launcher and editor at
`http://127.0.0.1:8080`. The web build needs the Rust `wasm32-unknown-unknown`
target, Clang, Emscripten, Bun, uv and a `wasm-bindgen` CLI matching the version
in `Cargo.lock`. It can reuse the CLI from an Ebi web build.

`make nori-web-check` checks the browser target. `make nori-web` builds the
optimized static site in `target/nori-web/site`. Serve the whole directory over
HTTPS or loopback, including the codec worker, fonts and licenses. Use Chromium
with WebGPU and File System Access enabled. Grant local font and capture access
when prompted. File permissions and media links belong to the browser profile
and site origin. Reopen projects there or relink missing media in File Properties.

For playback profiling, check both WebGPU and browser compositing in
`chrome://gpu`. A hardware WebGPU adapter can still present through a software
compositor. Measure the first play separately from subsequent runs. Shader
compilation and decoder startup can affect the first few frames.

The preview, Inspect and video scopes use Ika’s GPU textures. Copy or save a
preview as a PNG at project resolution. WebM export transfers the finished
frames to WebCodecs and uses FFmpeg to mux VP8 video and Opus audio. Check
the rendered output when testing a browser or driver change. A valid frame
count alone can miss an empty canvas handoff.

Some native effects are unavailable in the browser. For example, export rejects
motion blur, stabilization and alpha masks. Use desktop rendering for projects
that depend on these effects or on audio-driven expressions.

Speech generation uses the configured compute server. The browser keeps generated
audio in IndexedDB alongside the project’s media links. Keep that site data when
moving or backing up a project. A copy of the project file alone omits this audio.

Both servers accept requests from any browser origin. The project server supports
native gRPC and gRPC-Web with the same authentication. The compute server uses
HTTP and MessagePack without a login. Any website that can reach it can submit
jobs and change its compute device.

## Nori components

Keep a `nori_ui::Tree` per window. Build components once and read signals in
the smallest component that uses them. For example, this button updates its
own selected state and gives the icon an accessible name.

```rust
use nori_ui::{Button, Icon, ResolvedTheme, Tree, signals::Runtime};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Action {
    Sidebar,
}

fn sidebar_button(runtime: &Runtime, redraw: impl Fn() + 'static)
    -> Tree<Action, ResolvedTheme>
{
    let (open, set_open) = runtime.create_signal(true);
    Tree::new(runtime, redraw, |mount| {
        mount.bind(move |_: &()| {
            let set_open = set_open.clone();
            Button::new("Toggle sidebar", Action::Sidebar)
                .selected(open.get())
                .on_click(move || set_open.update(|old| !*old))
                .child(Icon::new("sidebar-show-symbolic"))
        })
    })
}
```

Forward pointer motion and control events to the tree. Schedule a redraw when
the runtime requests a flush. `Tree::render` flushes queued writes and composes
retained layers on the Ika canvas. Request another frame while it returns
`true`. Otherwise include `tree.controls().next_redraw()` in the window's wake
deadlines so a blinking cursor can sleep between fades.

A retained view compares its theme and props once for the whole subtree.
Give a custom theme `Copy` and `PartialEq`, with equality covering every
value that affects rendering. You can also pass a reference to an immutable
theme. Keep application data in props and signals. Nori tracks the theme,
font environment and input state separately. A shape change updates hit
geometry even when all colors stay the same.

Use `frame.with_theme(theme, |local| …)` for a subtree such as fullscreen
playback controls. Text measurement, drawing and corner shapes use the
local theme. Siblings keep the parent's theme. For direct layer composition,
`layer.draw(frame, bounds, &props, render)` borrows props and keeps a copy
only when their value changes.

Use `Mount::component` for persistent state and cleanup, `Mount::keyed` for
lists, and `Mount::loading` for a pending branch. Bind a future to the component
with `scope.resource_async(fetch())`. Read the returned signal in a view to
switch from a loading indicator to the result. For refreshable data, keep
`let mut data = runtime.resource_async(fetch())` on the owner, subscribe to
`data.read()` and call `data.reload_async(fetch())` to replace a request.
The last settled value stays visible while refreshing. Use
`runtime.task_async(future)` and `try_take()` for a single consumer that
needs to move the result out. These APIs work on both native and web hosts.

On native hosts,
`Scope::resource` runs work on a worker and returns a read signal. The wake
callback must schedule a UI-thread flush. Use `Runtime::resource_with` to
install prepared assets on the UI thread before notifying readers.

Use `Button::on_click_async` when a button owns an operation. The same
handler runs for pointer, keyboard and accessibility activation. For example,
a refresh button can publish the response or error to a signal.

```rust
use nori_ui::{Button, signals::WriteSignal};

fn refresh_button(
    fetch: impl AsyncFn() -> Result<String, String> + 'static,
    status: WriteSignal<Result<String, String>>,
) -> Button<'static, u32> {
    Button::new("Refresh", 1).on_click_async(async move || {
        status.set(fetch().await);
    })
}
```

An async button ignores repeats and reports busy until the handler finishes.
Removing its input target cancels the future, including when scrolling a
retained layer entirely out of view. Keep longer operations on their owner.
For example, the editor stores its native chooser task on the window and
defers closing that window until the platform releases its parent handle.

Use `scope.spawn_local(future)` for work that lasts up to unmount, or retain
the handle from `runtime.spawn_local(future)` and drop it to cancel. For
several controls sharing one operation, keep a `runtime.action()`, call
`run(future)` on activation, and read `pending()` while drawing. Cancellation
drops the UI future. An external service may continue a request it already
received. Local futures can hold UI signals across an await. On native
platforms use `signals::run_blocking(move || load_from_disk(path)).await`
to return a worker result to the UI. Only the closure and result need to be
`Send`. On native hosts the wake callback passed to `Runtime::new`
must be `Send + Sync` and schedule a later UI-thread flush.

When several commands write to the same destination, store the callback from
`runtime.queued_action(handler)`.
It runs one request at a time and ignores consecutive duplicates while they
are outstanding. Use `runtime.queued_action_by(key, handler)` to move event
payloads into the handler without cloning them. Return `Some(key)` to merge
adjacent repeats or `None` to preserve every gesture. Dropping the callback
cancels the active future and discards waiting requests.

The editor uses one queue for timeline clipboard reads, writes, preview
text and frame copies. Copy Frame reserves its position before encoding
starts, so an immediate Paste waits for that image. Each paste captures its
own playhead and project when invoked. Native file staging runs on a worker
and the UI applies the result before the next redraw.

Create children once during setup and draw them inside the parent's paint
callback with `ui.draw(&mut child, bounds)`. When a child reads a signal, a
change invalidates that child and its enclosing layers. Unchanged siblings
reuse their GPU tiles. Keep modal boundaries outside those layers. Each
frame's `tree.controls().layer_stats()` counts newly recorded and reused
layers. Reusing a parent skips its descendants, so they don't count twice.

Apply the host’s text scale with `nori_ui::canvas::TextOptions::new(scale).scope(|| …)`
around measurement, rendering and any worker preflight. Nori tracks these
settings separately from display pixel density and invalidates retained text
when they change. Theme fonts such as `FontId::body()` scale automatically.
Use `sp(550.)` for a text-dependent breakpoint or `FontId::proportional(sp(18.))`
for a custom UI size. Keep fixed canvas annotations in logical pixels.
Measure rows at the available width and reuse that layout for scrolling,
hit testing and drawing.

Use `ToggleGroup` for mutually exclusive icon buttons. Its `.tabs()` variant
shows labels when space permits. Send `ControlEvent::FocusNext` for Tab and
`ControlEvent::GroupNext` for arrow keys. The latter returns `Dispatch::Ignored`
outside a group, letting the focused pane handle the key.

For inline editing, keep a `TextEntry` in the owning component and pass it
to `EditableLabel::draft` while editing. Keep the same action and accessible
name across both states. With `.numeric("X", "px")`, the prefix and unit
stay out of the editable text. Commit a vector before starting the next
axis edit so a Tab press sees the updated coordinates.

`SplitView` handles sidebar, rail, and overlay layouts. Use `TextField::show`
for editable content, `TextField::show_search` for a search box with a clear
action, and `EditableLabel` for click-to-edit labels. All three use the same
persistent `TextEntry` for selection, composition and caret geometry. Include
`entry.revision()` in the enclosing layer's props when editing borrowed state.
`SpinRow` uses that editor for the number between its label and step buttons.
Use `Frame::with_activation_area` to extend a control's hit area while keeping
its own hover and popup geometry. A `ComboRow` uses the full row for input
and positions the menu relative to its value. LiquidGlass opens at full size
over the selected option and fades on dismissal.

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

## Nori window automation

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
{"id":3,"method":"wait_for","selector":"dropdown.preferences","timeout_ms":5000}
{"id":4,"method":"click","target":"dropdown.preferences"}
{"id":5,"method":"wait_for","selector":"dialog.appearance","timeout_ms":5000}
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
selection boundaries. Password entries report masked text and byte offsets
into that masked value. The launcher search selector is `search.projects`.
F6 cycles visible panes, Shift+F6 reverses direction, and Primary+Tab cycles
the inspector tabs. Select a clip with the Pointer tool to expose the
inspector. Use the `inspector.section.*` controls to expand sections.
For a position vector, `property./transform/position.0` addresses X and
`property./transform/position.1` addresses Y. Click to type or drag
horizontally to adjust. Escape cancels the edit.

For a position graph, click `graph./transform/position.keyframes`.
The same prefix exposes `plot`, `previous`, `toggle` and `next`. Click the
ruler to seek, then use `toggle` to add or remove a key. Right-click
a segment for its interpolation options. Middle-drag pans the graph.

Click `graph./transform/position.expression` to edit the expression in
`graph./transform/position.source`. The `expand` button opens the same
editor in a dialog. Escape dismisses Find or completion first, then the
dialog. The `output` and `diagnostic` fields support selection and copying.

On an Ebi clip, choose Code and click `inspector.code` to focus the script.
Primary+F opens Find, Escape closes it, and Primary+S formats and saves.
Edits also save after 750 ms or when you leave the tab. In Inspect,
`inspector.seek`, `inspector.play`, `inspector.previous`, and `inspector.next`
operate on the selected clip. The main transport keeps its `button.*`
selectors. Expand branches with `inspector.tree.*` and read a fresh snapshot
after each expansion because visible row indices can change.

Open Properties with `inspector.info` or right-click a clip or track and
choose `dialog.inspect-properties`. Primary+F searches across categories.
Press Enter to reveal the matching row. On `dialog.info` and `dialog.file`,
use the accessible names of `dialog.field.*` to find selectable, read-only
values. For video with multiple streams, `dialog.track_id` and
`dialog.alpha_mask_video` choose the video and alpha mask streams.
Track controls include `dialog.enabled` and, for captions, `dialog.language`.

Color pickers open in independent, nonmodal windows.
Automation addresses the most recently opened picker until it closes.
Each picker uses its own focus and accessibility tree and shares the main
GPU device. Settings → Appearance applies changes immediately and
saves them for the next launch. The Adwaita window reads GNOME's window-button
layout on Linux and updates when the setting changes. These optional
environment values override the saved appearance at launch.

| Variable | Example | Effect |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | Overrides the saved style. Defaults to `liquid-glass` on macOS, `material-expressive` on Android, and `adwaita` elsewhere. The old `macos` value still works. |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | Sets the primary accent and chooses a contrast-safe foreground. |
| `SHRIMPLY_NORI_MATERIAL_SEED` | `#6750a4` | Overrides the system accent used for the light and dark Material palettes. Nori preserves the accent hue across HCT tones. |
