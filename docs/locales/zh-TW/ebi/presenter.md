# Presenter

Ebi 網頁預覽會自動以簡報模式開啟包含 `page()` 停頓點且時長有限的動畫。使用箭頭翻頁，點選四角圖示切換全螢幕模式。

* 開啟後即開始播放，並在第一個 `page()` 停頓點暫停。
* 按下 <kbd>Right</kbd>、<kbd>Page Down</kbd> 或 <kbd>Space</kbd> 前進至下一個停頓點。
* 按下 <kbd>Left</kbd> 或 <kbd>Page Up</kbd> 跳回上一個停頓點（或在轉場期間返回上一個已到達的停頓點）。
* 按下 <kbd>F11</kbd> 切換全螢幕；按下 <kbd>Escape</kbd> 退出全螢幕。

在需要暫停播放的外層動畫序列位置放置 `page()`。簡報器在最後一個 `page()` 之後的任何動畫結束時也會停止。一般 Ebi 算繪會將 `page()` 視為零持續時間。若需定時停留，請使用 `wait(duration)`。圖層會在各頁之間持續保留，因此前進時請將較早的元素隱藏或以動畫移出。

```ebi-scene
scenes/presenter.ebi
```

在 CLI 中，使用 `ebi render deck.ebi --page 1 --output slide.png` 算繪單一頁面，或使用 `ebi pages deck.ebi --output slides/` 一次匯出所有頁面。
