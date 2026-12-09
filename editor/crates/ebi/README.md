# Ebi

Initialize the bundled icon catalogs before building Ebi.

```sh
git submodule update --init --depth 1 external/adwaita-icon-theme external/icon-development-kit
```

Build the HTML player with `make -C editor/crates/ebi web`. See the [browser build](ARCHITECTURE.md#browser-build) for prerequisites and usage.

Start with the [Ebi Quickstart](../../../docs/source/ebi/quickstart.md) and see
[Editor Setup](../../../docs/source/ebi/editor-setup.md) for editor integrations.
