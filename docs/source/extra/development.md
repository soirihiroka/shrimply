# Contributing

Read the [contribution terms](https://github.com/soirihiroka/shrimply/blob/main/CONTRIBUTING.md)
before submitting a change.

## Documentation

The docs use the Bun version pinned in `docs/package.json`. Install Rust
through rustup and install Clang for the Ebi playground. The build installs
the Rust WebAssembly target and downloads the pinned wasm-bindgen CLI when
needed on Linux and macOS.

From the repository root, check out the icons used by the docs.

```console
$ git submodule update --init external/adwaita-icon-theme external/icon-development-kit
```

From `docs/`, run `bun install --frozen-lockfile` and `bun run dev` for
the live preview. From the repository root, `make docs-check` validates
links and anchors and builds `docs/build/`.

For Cloudflare Pages, use the repository root, `make docs` as the build
command, and `docs/build` as the output directory.
