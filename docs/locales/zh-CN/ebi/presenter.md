# Ebi Presenter

直接使用 `ebi-presenter deck.ebi` 打开有限页数的 2D 幻灯片。

* 打开后即开始播放，并在第一个 `page()` 停顿点暂停。
* 按 <kbd>Right</kbd>、<kbd>Page Down</kbd> 或 <kbd>Space</kbd> 前进到下一个停顿点。
* 按 <kbd>Left</kbd> 或 <kbd>Page Up</kbd> 跳回上一个停顿点（或在过渡动画期间返回最近到达的停顿点）。
* 按 <kbd>F11</kbd> 切换全屏；按 <kbd>Escape</kbd> 退出全屏。

在需要暂停播放的外层动画序列位置放入 `page()`。演示器在最后一个 `page()` 之后的任意动画结束时也会自动停止。普通 Ebi 渲染会将 `page()` 视为零时长。如需定时停留，请使用 `wait(duration)`。图层会在翻页时保留，因此在翻到下一页时请将先前的元素隐藏或通过动画移出。

```ebi
let first = <Text font_size={64pt}>First page</Text>
first
page()
first.shift([-120%, 0%], duration=0s)
let second = <Text font_size={64pt}>Second page</Text>
second
page()
second.shift([-120%, 0%], duration=300ms)
let third = <Text font_size={64pt}>Third page</Text>
third
page()
```

## 发布归档

以 `ebi-presenter-v` 开头的标签会将发布归档文件发布到 GitHub Releases：

* **Linux (x86_64)** 面向配备 Vulkan 以及 Wayland 或 X11 的 Ubuntu 26.04。
* **macOS (Apple Silicon)**：`lib/` 目录中包含原生库；请将该目录保留在可执行文件同级位置。
