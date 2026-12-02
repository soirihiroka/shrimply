# Ebi Architecture & Contributor Notes

Internal workspace layout, caching/performance architecture, headless Rust API,
and benchmark commands for Ebi contributors.

## Workspace crates

| Crate | Responsibility |
| --- | --- |
| `ebi-core` | Shared type/value model, checked rational arithmetic, scene tracks, relative layout, geometric verification |
| `ebi-data` | Bounded data decoding, Turso SQL, Tree-sitter grammars, and Rust text shaping |
| `ebi-lang` | Direct-source handwritten AST parser (no lexer/token stream), type checking, preparation, reflection, caching and hot-reload sessions |
| `ebi-render` | Tessellated scene recordings, bounded caches, and WebGPU passes for paths, clips, layers, and images |
| `ebi-web` | WebAssembly interpreter and direct WebGPU canvas presentation |
| `ebi-cli` | Headless commands and event-driven watch sessions |
| `ebi-runtime` | Source-driven preparation and retained sessions on desktop and Wasm, with a desktop filesystem watcher |
| `ebi-lsp` | Standalone Language Server Protocol binary over stdio |
| `ebi-presenter` | Native 2D deck presenter |
| `ebi-voxel` | Experimental sparse voxel data model, layout, procedural fields, and assertions |
| `ebi-voxel-render` | Experimental `wgpu`/WGSL voxel flat and path-traced renderer |

## Build, check, and benchmark commands

Run builds and checks outside the repository sandbox using `make`:

```sh
make -C crates/ebi check
make -C crates/ebi bench
make -C crates/ebi headless-check      # verifies the native compiler without text and media features
make -C crates/ebi web-check           # checks wasm32-unknown-unknown
make -C crates/ebi headless-bench      # repeated duration edits over 10k-row data source
make -C crates/ebi lsp-build
make -C crates/ebi lsp-check
make -C crates/ebi presenter-release
make -C crates/ebi text-wrapping-check
make -C crates/ebi edit-latency-bench
make -C crates/ebi runtime-hot-bench
make -C crates/ebi voxel-check
make -C crates/ebi voxel-gpu-check
make -C crates/ebi voxel-procedural-check
make -C crates/ebi voxel-procedural-bench
make -C crates/ebi voxel-bench
make -C crates/ebi voxel-storage-bench
make -C crates/ebi voxel-valley-bench
```

From the repository root, additional Ebi performance checks include
`make performance-check`, `make perf-reload-bench`, `make demand-bench`,
`make hot-reload-memory-bench`, `make plot-bench`, and `make markup-bench`.

Voxel profiling environment overrides: `EBI_VOXEL_PROFILE_SOURCE`,
`EBI_VOXEL_PROFILE_SMALL=1` (64×36 sweep), and
`EBI_VOXEL_PROFILE_PREVIEW=1` (flat preview at 1280×720).

## Browser build

Install the `wasm32-unknown-unknown` Rust target and the `wasm-bindgen` CLI
version pinned in [Cargo.lock](Cargo.lock). Install Clang and Bash for the
bundled Tree-sitter grammars and Bun to package the browser player.

```sh
rustup target add wasm32-unknown-unknown
make -C crates/ebi web
bun -e 'Bun.serve({port:8080,fetch(req){const path=new URL(req.url).pathname;return new Response(Bun.file("crates/ebi/target/web"+(path==="/"?"/index.html":path)))}})'
```

Open `http://localhost:8080` in a browser with WebGPU. For a deployment, serve
the generated files over HTTPS. The player runs the Rust interpreter and sends
2D and voxel frames directly to the canvas. `ebi-editor` owns the shared
expression editor’s buffer, undo history, completion, and editing commands.
Shrimply’s Skia component draws that buffer natively. The browser’s canvas
editor uses the same buffer through WebAssembly.

Taffy lays out boxes on desktop and in WebAssembly. Parley uses HarfRust to
shape text and Skrifa supplies the glyph outlines. Ebi tessellates outlines with
Lyon and draws them with WebGPU. The HTML player downloads JetBrains Mono for
default labels, CodeView, and the source editor. The bundle contains zero font
files.

```ebi
let font = Font(["JetBrains Mono", "monospace"])
let label = Label("JetBrains Mono", font=font)
Animation(children=[label])
```

Use `Font("assets/typeface.ttf")` to load a TrueType or OpenType file from the
project. Use an ordered family list to select an installed or Google Fonts
family and give it a fallback. Native file-backed hosts use the shared HTTP
asset cache. Browser downloads are bounded and subject to the server's CORS
policy.

The Wasm `ebi-runtime::SourceRuntime` accepts a host-provided `Sources` reader.
The HTML `Player` supplies files through `set_source(path, bytes)`.
Call `load_with_fonts(entry)` to prepare the project and resolve downloads and
texture bakes, then `draw_async(milliseconds)` to present a frame. Embedders
can use synchronous `load` and `draw` for prepared resources, and can call
`Player.create(canvas, false)` to skip default font downloads when supplying
their own font files.
The optional third argument selects the viewport frame rate. The playground
estimates it from browser repaint timing, with 60 FPS as the fallback.

Desktop and browser share Turso queries and DataFrame operations, Tree-sitter
syntax trees, and CodeView wrapping, scrolling, and transitions. CodeView uses
the shared paragraph layout and composes ordinary Text, Box, and Line elements
from source ranges and styles. Both render
static PNG, JPEG, SVG paths, linear gradients, and 2D texture bakes on the
shared WebGPU renderer. Browser playback presents directly to the canvas.
When a texture bake needs pixels for subsequent Ebi code, the browser awaits
WebGPU readback. Desktop PNG and video export also use readback.

## Headless Rust API

```rust
use std::collections::BTreeMap;
use ebi_lang::{Engine, FileSources, Reload, Session};

let sources = FileSources::new("examples").unwrap();
let mut engine = Engine::default();
let prepared = engine.prepare("hello.ebi", &sources, &BTreeMap::new()).unwrap();
assert!(!prepared.animation.layers.is_empty());

let mut session = Session::new("hello.ebi");
match session.poll(&sources) {
    Reload::Updated { revision, prepared, changed_elements } => {
        // Publish this complete revision to the host's playback system.
    }
    Reload::Failed { diagnostic, last_good_revision } => {
        // Display the diagnostic and mark the last-good animation as stale.
    }
    Reload::Unchanged => {}
}
```

## Preparation, caching, and runtime internals

- **Feature boundaries**: `ebi-lang` and `ebi-data` build with `default-features = false`, retaining parsing, type checking, data decoders, SQLite, syntax trees, checkpoints, and duration evaluation. Desktop runtime builds enable `native-text` and `media`. The Wasm runtime enables portable shaping, layout, and media without GTK, Pango, or Cairo.
- **Preparation modes**: `Engine::preparation` selects `Preparation::Full` (headless default; evaluates all bindings) or `Preparation::Demand` (interactive runtime; defers zero-time immutable `read`/`decode`/`query` expressions and unread signals until needed).
- **Checkpoints & persistent collections**: Parsed modules, pure expression results, decoded assets, and root-statement execution checkpoints are cached with independent entry and byte budgets. `imbl` maps/vectors share tree nodes; restoring a checkpoint does not copy large tables or geometry. Reference-counted payloads release ownership when dropped (no tracing GC).
- **Time map & diffing**: `Prepared::time_map` maps source spans to timeline ranges using compact winner runs and indexed periodic clocks bounded by `Limits::max_time_map_bytes`. `TimelineDiff` computes conservative visual invalidation intervals so layout, WebGPU scene recording, and pixel LRU caches preserve unchanged intervals across edits.
- **Background runtime**: `ebi-runtime::Runtime::open(path)` prepares on a worker and uses native filesystem notifications (debounced, no polling). `Runtime::snapshot()` never blocks on I/O on the caller thread. `set_waker` notifies the host outside state locks.
- **Grammar registry**: `ebi-data` exposes `Grammar::new`, `parse_with`, and native parser registration while keeping native Tree-sitter trees directly.
- **Performance diagnostics**: `P001` (per-statement interpreted operation budget), `P002` (preparation latency), `P003` (expensive SQLite query), `P004` (slow native bulk operation). Hard limits and thresholds are configured through `Limits` (including `Limits.max_native_work`).
