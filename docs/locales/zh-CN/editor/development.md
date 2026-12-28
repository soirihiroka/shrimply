# 编辑器开发

从源码构建 Shrimply 至少需要 **70 GB** 可用磁盘空间（**推荐 200 GB 以上**）。请通过根目录的 `Makefile` 运行所有 Rust 构建和检查任务。

## Fedora

```console
$ git submodule update --init --recursive
$ make deps-fedora
$ make build
```

`make dev` 会构建并启动 Shrimply，并将日志输出到 `target/shrimply-dev.log`。

## Nix

需要 x86-64 Linux 上的 Nix 2.27+，并使用 [NixOS CUDA 二进制缓存](https://wiki.nixos.org/wiki/CUDA#Setting_up_CUDA_Binary_Cache)：

```console
$ git submodule update --init --recursive
$ nix build --accept-flake-config
$ ./result/bin/shrimply
```

运行 `nix develop --accept-flake-config` 进入交互式开发 shell。

## Web 构建

需要 `wasm32-unknown-unknown` 目标、Clang、Emscripten、Bun、`uv` 以及 `Cargo.lock` 中固定版本的 `wasm-bindgen` CLI：

```console
$ git submodule update --init --recursive
$ make dev-nori-web
```

`make nori-web` 会将静态站点构建到 `target/nori-web/site`（通过 HTTPS 或 `localhost` 提供服务；浏览器存储与用法请参阅 [Web](web.md)），`make nori-web-check` 用于检查浏览器目标。

## 工具覆盖、检查与 Docker

- **Slang：** 构建过程中自动下载；如需使用本地安装，请设置 `SLANG_LIBRARY_DIR` 和 `SLANG_INCLUDE_DIR`。
- **SPIR-V 工具：** 当不在 `PATH` 中时，请设置 `SPIRV_OPT` 和 `SPIRV_VAL`。
- **FFmpeg：** `make linux-ffmpeg` 会构建 `external/ffmpeg` 下的固定版本检出。

```console
$ make check
$ make test
$ docker buildx build --target export --output type=local,dest=dist/stage .
```

在 macOS 上，`make check` 会跳过 Python 和文档检查。

## 窗口自动化与主题覆盖

使用 `SHRIMPLY_NORI_INSPECT=1` 启动调试构建（传入项目路径即可打开编辑器窗口），并在 stdin 发送以换行符分隔的 JSON 命令（`wait_for`、`snapshot`、`click`、`move`、`drag`、`scroll`、`press`、`type`、`screenshot`、`close`）；响应会按 `id` 匹配并在 stdout 返回：

```json
{"id":0,"method":"wait_for","selector":"preview","timeout_ms":15000}
{"id":1,"method":"snapshot"}
{"id":2,"method":"screenshot","path":"/tmp/nori-editor.png"}
{"id":3,"method":"screenshot","crop":"preview","path":"/tmp/nori-preview.png"}
{"id":4,"method":"screenshot","crop":[16,48,280,120],"path":"/tmp/nori-detail.png"}
{"id":5,"method":"click","target":"button.project-menu"}
{"id":6,"method":"close"}
```

在发出依赖编辑器就绪的命令前，请先等待 `wait_for` 回复。省略 `crop` 可截取整帧。如需截取局部，可使用 `snapshot` 中的节点 ID（如 `preview`、`inspector` 或 `timeline`）或其逻辑窗口坐标边界 `[x, y, width, height]`。Ika 截取合成后的像素（含重叠 UI）；Nori 会考虑窗口边距和显示缩放，向外取整到整数像素并裁剪到帧范围内。回复包含物理像素 `origin`、`width` 和 `height`。空区域或完全超出屏幕的裁剪会返回错误且不写入文件。

| 环境变量 | 示例 | 效果 |
| --- | --- | --- |
| `SHRIMPLY_NORI_THEME` | `material-expressive` | 覆盖窗口样式（macOS 上为 `liquid-glass`，Android 上为 `material-expressive`，其他平台为 `adwaita`）。 |
| `SHRIMPLY_NORI_PRIMARY` | `#005fb8` | 覆盖主题强调色（以及 Material Expressive 种子颜色）。 |

## 许可协议

Shrimply 采用 GNU General Public License 第 3 版或更高版本授权。关于非自由 GPU SDK、相机 RAW、FDK AAC 和模型权重的条款，请参阅[许可协议](../licenses.md)。
