# Neovim

Neovim 集成支持 `.ebi` 以及旧版 `.sanim` 文件，需使用 Neovim 0.11 或更高版本及其内置 LSP 客户端。

## 配置

克隆 Shrimply 仓库，并将以下内容添加到 `init.lua` 中，注意替换为本地检出仓库的绝对路径。

```lua
vim.opt.runtimepath:prepend('/path/to/shrimply/editor/crates/ebi/editors/neovim')
vim.lsp.enable('ebi')
```

请将这些代码行放在 `init.lua` 中任何显式 `filetype on` 或 `filetype plugin indent on` 命令之前。

请安装 [Shrimply CLI](../../editor/cli.md)，或将独立版 `ebi-lsp` 放入 `PATH`。关于独立构建命令和实时项目值功能，请参阅[语言服务器配置](language-server.md)。打开一个 Ebi 文件并运行 `:checkhealth vim.lsp`，即可查看服务器是否已成功附加。

如需覆盖启动命令，请在 `vim.lsp.enable('ebi')` 之前添加以下配置。省略 `--project` 及其路径可让 Shrimply 根据每个已保存文件自动发现项目。

```lua
vim.lsp.config('ebi', {
  cmd = { '/path/to/shrimply', 'ebi', 'lsp', '--project', '/path/to/project.shrimplydb' },
})
```

如果独立可执行文件位于自定义路径，请使用 `cmd = { '/path/to/ebi-lsp' }`。

## 编辑

Ebi 缓冲区使用 `#` 作为注释符并采用四个空格缩进。语言服务器提供语义高亮和诊断功能。在普通模式下按 `K` 查看悬停信息，或在插入模式下按 `Ctrl-X Ctrl-O` 触发补全。使用 `:lua vim.lsp.buf.definition()` 跳转到定义，使用 `:lua vim.lsp.buf.format()` 格式化缓冲区。要在当前缓冲区显示推断类型提示（inlay hints），请运行 `:lua vim.lsp.inlay_hint.enable(true, { bufnr = 0 })`。
