# Ebi Presenter

`ebi-presenter deck.ebi` を使って、有限の 2D スライドデッキを直接開きます。

* 開くと再生が始まり、最初の `page()` の停止位置で一時停止します。
* <kbd>Right</kbd>、<kbd>Page Down</kbd>、または <kbd>Space</kbd> で次の停止位置へ進みます。
* <kbd>Left</kbd> または <kbd>Page Up</kbd> で前の停止位置へ戻ります（トランジション中は最後に到達した停止位置へ戻ります）。
* <kbd>F11</kbd> で全画面表示を切り替え、<kbd>Escape</kbd> で全画面表示を終了します。

再生を一時停止したい箇所の外側のアニメーションシーケンスに `page()` を配置してください。また、最後の `page()` の後にアニメーションがある場合、その末尾でもプレゼンターは停止します。通常の Ebi レンダリングでは `page()` は長さゼロとして扱われます。時間指定の待機には `wait(duration)` を使用してください。レイヤーはページをまたいで維持されるため、進む際には前の要素を非表示にするかアニメーションで退場させてください。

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

## リリースアーカイブ

`ebi-presenter-v` で始まるタグにより、GitHub Releases にリリースアーカイブが公開されます。

* **Linux (x86_64)** は Vulkan および Wayland または X11 を備えた Ubuntu 26.04 を対象としています。
* **macOS (Apple Silicon)**：`lib/` にネイティブライブラリが含まれています。このディレクトリは実行ファイルと同じ場所に置いてください。
