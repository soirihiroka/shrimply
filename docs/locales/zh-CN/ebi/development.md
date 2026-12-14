# Ebi 开发

在仓库根目录下初始化图标子模块，并构建或检查 Ebi 工作区：

```console
$ git submodule update --init --depth 1 external/adwaita-icon-theme external/icon-development-kit
$ make -C editor/crates/ebi build
$ make ebi-check
```

如需将 WebAssembly 浏览器播放器构建到 `editor/crates/ebi/target/web`，请先安装 `wasm32-unknown-unknown` 编译目标、Clang、Bun 以及 `Cargo.lock` 中指定的 `wasm-bindgen` 版本，然后运行 `make -C editor/crates/ebi web`。

## 内置图标与字体

Ebi 按各自对应的开源许可证内置了第三方图标库和数学字体：

- **Microsoft Fluent UI System Icons** (MIT) — [Fluent UI System Icons 许可证](../_ebi/Fluent-LICENSE)
- **Google Material Symbols** (Apache 2.0) — [Material Symbols 许可证](../_ebi/Material-LICENSE)
- **RaTeX** (MIT) 与 **KaTeX 数学字体** (SIL Open Font License 1.1) — 详见 [THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
