# 參與貢獻

提交變更前，請先閱讀[貢獻條款](https://github.com/soirihiroka/shrimply/blob/main/CONTRIBUTING.md)。

## 文件

本文件使用 `docs/package.json` 中指定的 Bun 版本。請透過 rustup 安裝 Rust，並安裝 Clang 以供 Ebi 試驗場使用。在 Linux 與 macOS 上有需要時，建置流程會自動安裝 Rust WebAssembly 目標平台並下載指定版本的 wasm-bindgen CLI。

請在儲存庫根目錄簽出文件所使用的圖示。

```console
$ git submodule update --init external/adwaita-icon-theme external/icon-development-kit
```

進入 `docs/` 目錄後，執行 `bun install --frozen-lockfile` 與 `bun run dev` 以啟動即時預覽。在儲存庫根目錄執行 `make docs-check` 可驗證連結與錨點並建置 `docs/build/`。

若使用 Cloudflare Pages，請將根目錄設為儲存庫根目錄、建置指令設為 `make docs`，並將輸出目錄設為 `docs/build`。
