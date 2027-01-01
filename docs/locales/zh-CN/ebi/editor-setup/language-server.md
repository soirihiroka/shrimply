# 语言服务器

VS Code、Zed 和 Neovim 集成会依次检查 `PATH`、`~/.local/bin/shrimply` 以及标准 macOS 应用程序位置中的 [Shrimply CLI](../../editor/cli.md)，若均未找到，则回退到 `PATH` 中的独立版 `ebi-lsp`。

## 悬停显示实时项目值

使用 `shrimply ebi lsp` 时，在已保存的 `.ebi` 文件中将光标悬停在 `reflect(...)` 输入上，会显示当前活跃的 Shrimply 项目会话中每个匹配片段的解析值。系统会自动发现上级目录中的项目，也可以显式传入 `--project /path/to/project.shrimplydb`。保存缓冲区即可查看实时值。

## 其他支持 LSP 的编辑器

任何配备标准 stdio LSP 客户端的编辑器都可以运行 `shrimply ebi lsp`（或运行通过 `make -C editor/crates/ebi lsp-build` 构建的独立版 `ebi-lsp`）。
