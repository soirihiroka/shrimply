# GitHub Copilot

在片段检查器的 **源码** 标签页中编辑[属性表达式](../../ebi/expressions.md)和 `.ebi` 文件时，Shrimply 可以显示 GitHub Copilot 行内建议。选择 **预览** 查看动画，选择 **源码** 返回代码。

## 配置

1. 打开 **设置 → 集成 → GitHub Copilot**。
2. 如果看到 **安装**，点击它即可从 npm 下载独立的[GitHub Copilot 语言服务器](https://github.com/github/copilot-language-server-release#readme)。Shrimply 会校验下载内容并为其安装到当前用户账户。如果 Shrimply 已在你的 `PATH` 中找到 `copilot-language-server`，可以跳过此步骤。
3. 选择 **登录**，并在打开的 GitHub 页面中输入 Shrimply 显示的设备代码。

该安装程序支持 x64 和 ARM64 架构的 Linux、macOS 和 Windows。无需安装 Node.js、npm 或 Bun 即可运行。

后续启动时，Shrimply 会自动恢复已保存的登录状态。

## 行内建议

使用 **GitHub Copilot** 下的 **行内建议** 开关，可以在保持登录状态的同时开启或关闭建议。启用后，Shrimply 会将当前表达式及相关的 Ebi 参考文本，或当前 Ebi 文件的源码分享给 GitHub Copilot。

建议会显示在行尾：

- <kbd>Tab</kbd>：接受建议
- <kbd>Esc</kbd>：关闭建议
- <kbd>Ctrl+Shift+Space</kbd>：手动请求建议
