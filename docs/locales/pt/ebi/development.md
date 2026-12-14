# Desenvolvimento do Ebi

A partir da raiz do repositório, inicialize os submódulos de ícones e compile ou verifique o workspace do Ebi:

```console
$ git submodule update --init --depth 1 external/adwaita-icon-theme external/icon-development-kit
$ make -C editor/crates/ebi build
$ make ebi-check
```

Para compilar o reprodutor WebAssembly para navegador em `editor/crates/ebi/target/web`, instale o alvo `wasm32-unknown-unknown`, Clang, Bun e a versão do `wasm-bindgen` fixada em `Cargo.lock`, e então execute `make -C editor/crates/ebi web`.

## Recursos gráficos e fontes incluídos

O Ebi inclui catálogos de ícones de terceiros e fontes matemáticas sob suas respectivas licenças de código aberto:

- **Microsoft Fluent UI System Icons** (MIT) — [Licença do Fluent UI System Icons](../_ebi/Fluent-LICENSE)
- **Google Material Symbols** (Apache 2.0) — [Licença do Material Symbols](../_ebi/Material-LICENSE)
- **RaTeX** (MIT) e **fontes matemáticas KaTeX** (SIL Open Font License 1.1) — veja [THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
