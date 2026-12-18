# Ebi Presenter

在 Ebi 網頁預覽中選擇 **Present**，即可播放時長有限的簡報。選擇 **Fullscreen** 進入全螢幕，選擇 **Done** 返回時間軸。

* 開啟後即開始播放，並在第一個 `page()` 停頓點暫停。
* 按下 <kbd>Right</kbd>、<kbd>Page Down</kbd> 或 <kbd>Space</kbd> 前進至下一個停頓點。
* 按下 <kbd>Left</kbd> 或 <kbd>Page Up</kbd> 跳回上一個停頓點（或在轉場期間返回上一個已到達的停頓點）。
* 按下 <kbd>F11</kbd> 切換全螢幕；按下 <kbd>Escape</kbd> 退出全螢幕。

在需要暫停播放的外層動畫序列位置放置 `page()`。簡報器在最後一個 `page()` 之後的任何動畫結束時也會停止。一般 Ebi 算繪會將 `page()` 視為零持續時間。若需定時停留，請使用 `wait(duration)`。圖層會在各頁之間持續保留，因此前進時請將較早的元素隱藏或以動畫移出。

```ebi-demo-open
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
