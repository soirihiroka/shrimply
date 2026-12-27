# Dependency patches

Keep upstream submodules in `external/` clean. Put each patch under `patch/<dependency>/` with paths relative to the upstream root (`-p1`). Register it in `packaging/native_sources.py` in application order. The source cache includes the pinned revision and ordered patch contents.

## Rust dependencies

Run `make prepare-rust-sources` to refresh `target/winit` and `target/wgpu`. The Makefiles do this before Cargo reads the manifests referenced by `[patch.crates-io]`. A crate's `build.rs` runs too late to supply those manifests. Ebi and the standalone decoder only need wgpu.

Nori's window and input integration lives in `editor/crates/nori/crates/nori-winit`. Only changes to upstream winit belong here.

## FFmpeg

The Linux, macOS and Android builders stage patched sources in their build caches. Windows applies its patches through the vcpkg overlay. Linux, Windows, Nix and Flatpak share `ffmpeg/nvenc-alpha.patch`. Keep the native package recipes and CI cache inputs in sync when changing the patch set.
