# 编辑器开发

从源码构建 Shrimply 至少需要 **70 GB** 可用磁盘空间（**推荐 200 GB 以上**）。所有 Rust 命令均通过根目录的 `Makefile` 运行。

## Fedora

```console
$ git submodule update --init --recursive
$ make deps-fedora
$ make build
```

`make dev` 会构建并启动 Shrimply，并将日志输出到 `target/shrimply-dev.log`。

## Nix

需要 Nix 2.27+（x86_64 Linux），并使用 [NixOS CUDA 二进制缓存](https://wiki.nixos.org/wiki/CUDA#Setting_up_CUDA_Binary_Cache)：

```console
$ git submodule update --init --recursive
$ nix build --accept-flake-config
$ ./result/bin/shrimply
```

运行 `nix develop --accept-flake-config` 进入开发环境 shell。

## Web 构建

需要 `wasm32-unknown-unknown` 目标、Clang、Emscripten、Bun、`uv` 以及与 `Cargo.lock` 版本匹配的 `wasm-bindgen` CLI：

```console
$ make dev-nori-web
```

`make nori-web` 会将静态站点构建到 `target/nori-web/site`（请在启用了 WebGPU 和 File System Access 的 Chromium 中通过 HTTPS 或本地回环地址提供服务）。`make nori-web-check` 用于检查浏览器目标。

## 工具覆盖

- **Slang**：构建过程中自动下载；如需使用本地副本，请设置 `SLANG_LIBRARY_DIR` 和 `SLANG_INCLUDE_DIR`。
- **SPIR-V 工具**：如果不在 `PATH` 中，请设置 `SPIRV_OPT` 和 `SPIRV_VAL`。
- **FFmpeg**：`make linux-ffmpeg` 会从 `external/ffmpeg` 构建固定版本的 FFmpeg。

## 检查与 Docker

```console
$ make check
$ make test
$ docker buildx build --target export --output type=local,dest=dist/stage .
```

在 macOS 上，`make check` 会跳过 Python 和文档检查。

## 窗口自动化与主题覆盖

使用 `SHRIMPLY_NORI_INSPECT=1` 运行调试构建（传入项目路径即可打开编辑器窗口），并在标准输入（stdin）发送以换行符分隔的 JSON 请求（`wait_for`、`snapshot`、`click`、`move`、`drag`、`scroll`、`press`、`type`、`screenshot`、`close`）；响应会按 `id` 匹配并在标准输出（stdout）返回。

```json
{"id":0,"method":"wait_for","selector":"button.project-menu","timeout_ms":15000}
{"id":1,"method":"snapshot"}
{"id":2,"method":"click","target":"button.project-menu"}
{"id":3,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":4,"method":"close"}
```

可选环境变量可在启动时覆盖已保存的外观设置：

| 变量 | 示例 | 效果 |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | 覆盖窗口样式（macOS 上为 `liquid-glass`，Android 上为 `material-expressive`，其他平台为 `adwaita`）。 |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | 覆盖主题强调色（以及 Material Expressive 的种子颜色）。 |

## 许可协议

Shrimply 采用 GNU General Public License 第 3 版或更高版本授权。关于非自由 GPU SDK、相机 RAW 和 FDK AAC 的条款，请参阅[许可协议](../licenses.md#nonfree-sdk-and-codec-terms)；关于相机 RAW 工作进程的配置，请参阅[非自由编解码器](integrations/nonfree-codecs.md)。
