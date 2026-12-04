# Contributing

Read the [contribution terms](https://github.com/soirihiroka/shrimply/blob/main/CONTRIBUTING.md)
before submitting a change.

## Documentation

The docs use the Bun version pinned in `docs/package.json`. Building the
Ebi playground requires Clang and the Rust WebAssembly target.

From `docs/`, run `bun install --frozen-lockfile` and `bun run dev` for
the live preview. From the repository root, `make docs-check` validates
links and anchors and builds `docs/build/`.

For Cloudflare Pages, use the repository root, `make docs` as the build
command, and `docs/build` as the output directory.
