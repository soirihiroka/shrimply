# Contribuir

Lee los [términos de contribución](https://github.com/soirihiroka/shrimply/blob/main/CONTRIBUTING.md) antes de enviar un cambio.

## Documentación

La documentación utiliza la versión de Bun fijada en `docs/package.json`. Instala Rust mediante rustup e instala Clang para el entorno de pruebas de Ebi. La compilación instala el destino WebAssembly de Rust y descarga la CLI fijada de wasm-bindgen cuando es necesario en Linux y macOS.

Desde la raíz del repositorio, obtén los iconos que utiliza la documentación.

```console
$ git submodule update --init external/adwaita-icon-theme external/icon-development-kit
```

Desde `docs/`, ejecuta `bun install --frozen-lockfile` y `bun run dev` para obtener la vista previa en vivo. Desde la raíz del repositorio, `make docs-check` valida los enlaces y anclas y compila `docs/build/`.

Para Cloudflare Pages, utiliza la raíz del repositorio, `make docs` como comando de compilación y `docs/build` como directorio de salida.
