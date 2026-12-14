# Ebi 開發

在儲存庫根目錄中初始化圖示子模組，並建置或檢查 Ebi 工作區：

```console
$ git submodule update --init --depth 1 external/adwaita-icon-theme external/icon-development-kit
$ make -C editor/crates/ebi build
$ make ebi-check
```

若要將 WebAssembly 瀏覽器播放器建置至 `editor/crates/ebi/target/web`，請安裝 `wasm32-unknown-unknown` 目標、Clang、Bun 以及 `Cargo.lock` 中指定的 `wasm-bindgen` 版本，然後執行 `make -C editor/crates/ebi web`。

## 內建素材與字型

Ebi 內建了多組第三方圖示目錄與數學字型，並依各自的開源授權條款提供：

- **Microsoft Fluent UI System Icons**（MIT）— [Fluent UI System Icons 授權條款](../_ebi/Fluent-LICENSE)
- **Google Material Symbols**（Apache 2.0）— [Material Symbols 授權條款](../_ebi/Material-LICENSE)
- **RaTeX**（MIT）與 **KaTeX math fonts**（SIL Open Font License 1.1）— 請參閱 [THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
