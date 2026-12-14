# 参与贡献

提交更改前，请阅读[贡献条款](https://github.com/soirihiroka/shrimply/blob/main/CONTRIBUTING.md)。

## 文档

文档使用 `docs/package.json` 中固定版本的 Bun。请通过 rustup 安装 Rust，并为 Ebi 演练场（playground）安装 Clang。在 Linux 和 macOS 上，构建过程会在需要时安装 Rust WebAssembly 目标并下载固定版本的 wasm-bindgen CLI。

在仓库根目录下检出文档所使用的图标。

```console
$ git submodule update --init external/adwaita-icon-theme external/icon-development-kit
```

在 `docs/` 目录下运行 `bun install --frozen-lockfile` 和 `bun run dev` 以启动实时预览。在仓库根目录下运行 `make docs-check` 可验证链接和锚点，并构建 `docs/build/`。

若部署到 Cloudflare Pages，请将根目录设为仓库根目录，构建命令设为 `make docs`，输出目录设为 `docs/build`。
