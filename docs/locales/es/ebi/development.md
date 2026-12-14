# Desarrollo de Ebi

Desde la raíz del repositorio, inicializa los submódulos de iconos y compila o comprueba el espacio de trabajo de Ebi:

```console
$ git submodule update --init --depth 1 external/adwaita-icon-theme external/icon-development-kit
$ make -C editor/crates/ebi build
$ make ebi-check
```

Para compilar el reproductor WebAssembly para navegador en `editor/crates/ebi/target/web`, instala el destino `wasm32-unknown-unknown`, Clang, Bun y la versión de `wasm-bindgen` fijada en `Cargo.lock`, y luego ejecuta `make -C editor/crates/ebi web`.

## Recursos gráficos y fuentes incluidos

Ebi incluye catálogos de iconos de terceros y fuentes matemáticas bajo sus respectivas licencias de código abierto:

- **Microsoft Fluent UI System Icons** (MIT) — [Licencia de Fluent UI System Icons](../_ebi/Fluent-LICENSE)
- **Google Material Symbols** (Apache 2.0) — [Licencia de Material Symbols](../_ebi/Material-LICENSE)
- **RaTeX** (MIT) y **fuentes matemáticas KaTeX** (SIL Open Font License 1.1) — consulta [THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
