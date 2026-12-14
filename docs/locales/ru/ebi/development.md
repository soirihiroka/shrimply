# Разработка Ebi

Из корня репозитория инициализируйте подмодули с иконками и соберите или проверьте рабочее пространство Ebi:

```console
$ git submodule update --init --depth 1 external/adwaita-icon-theme external/icon-development-kit
$ make -C editor/crates/ebi build
$ make ebi-check
```

Чтобы собрать браузерный плеер на базе WebAssembly в `editor/crates/ebi/target/web`, установите целевую платформу `wasm32-unknown-unknown`, Clang, Bun и версию `wasm-bindgen`, зафиксированную в `Cargo.lock`, затем выполните `make -C editor/crates/ebi web`.

## Встроенная графика и шрифты

В Ebi включены сторонние каталоги иконок и математические шрифты под соответствующими открытыми лицензиями:

- **Microsoft Fluent UI System Icons** (MIT) — [лицензия Fluent UI System Icons](../_ebi/Fluent-LICENSE)
- **Google Material Symbols** (Apache 2.0) — [лицензия Material Symbols](../_ebi/Material-LICENSE)
- **RaTeX** (MIT) и **математические шрифты KaTeX** (SIL Open Font License 1.1) — см. [THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
