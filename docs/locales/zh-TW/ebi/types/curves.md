# 曲線

```ebi-demo-open
let route = Curve(keys=[
    Keyframe(time=0s, value=-138pt, interpolation="linear"),
    Keyframe(time=1s, value=0pt),
    Keyframe(time=2s, value=138pt),
    Keyframe(time=3s, value=-138pt)
])
mut position_x = -138pt
let track = <Box w-300 h-4 rounded-full bg-dark3 x_align={Align.Center} y_align={Align.Center}/>
let marker = <Box w-34 h-34 rounded-full fill="green3" position={[position_x,0pt]} x_align={Align.Center} y_align={Align.Center}/>
track
marker
animate(position_x, curve=route)
```

將第一個關鍵影格的內插方式變更為 `"hold"`。圓點會停留在其第一個位置，直到下一個關鍵影格為止。`"linear"` 會以穩定速率移動，而 `"bezier"` 則會平滑緩動經過各個關鍵影格。

## 關鍵影格數值

`Curve<T>` 會將時間對應至數值純量或固定大小的數值列表（List）。

```ebi-signature
curve.sample(time: Duration): T
curve.at(progress: Number): T
curve.duration(): Duration
```

`sample` 使用確切的時間戳記；`at` 使用正規化進度 0..1。超出關鍵影格區間的值會維持最接近端點的值。負數時間會失敗報錯。

`animate` 接受帶有持續時間的 `to=`，或是 `curve=`。使用曲線時，持續時間預設為其最後一個時間戳記；明確指定持續時間則會重新調整其時間。`ease` 無法與 `curve` 同時使用。

## 關鍵影格引數

`Keyframe(time: Duration, value: T, ...)` 會傳回用於 `Curve(keys=[...])` 的記錄。所有關鍵影格都必須具有相符的單位與列表長度。

| 引數 | 型別 / 預設值 | 意義 |
| --- | --- | --- |
| `time` | `Duration`；必填 | 時間戳記；第一個關鍵影格為零，後續時間嚴格遞增。 |
| `value` | 數值純量或固定大小的數值列表；必填 | 該關鍵影格的數值。 |
| `interpolation` | `"bezier"`（預設）、`"linear"`、`"hold"` | 此關鍵影格如何連接至下一個關鍵影格。 |
| `tangents` | `"auto_clamped"`（預設）、`"auto"`、`"manual"` | 附帶或不附帶過衝限制的自動控制柄，或手動控制柄。 |
| `handle_in` / `handle_out` | 選用 `{time: Duration, value: T}` | 相對於此關鍵影格的偏移量；進入時間為非正數，離開時間為非負數。 |

反射（Reflect）關鍵影格列表即可在 Shrimply 中編輯它。曲線允許 2–4096 個關鍵影格、最多 256 個通道以及 65,536 個關鍵影格/通道分量；有限持續時間最長為兩小時。在每個區段內，控制柄必須保持順序正確。

## 幾何路徑

`Curve(points=[[0,0], [10,20], [30,20]])` 會定義一條不含時鐘的路徑。`at(progress)` 沿路徑取樣距離；`direction(progress)` 傳回其切線。為純量進度值製作動畫即可控制移動速度。具時間性的 `sample`、`duration` 與 `animate(curve=...)` 需要關鍵影格。

將 2D 路徑作為 `move_to` 的目標傳入。其首尾兩點會設定元素的起點與終點位置。在每個點上請使用兩個 `pt` 座標或兩個百分比，且全程必須使用相同的單位。

```ebi
let arc = Curve(points=[[-120pt, 80pt], [0pt, -75pt], [120pt, 80pt]])
marker.move_to(arc, duration=800ms)
```

幾何路徑預設使用線性計時，並接受 `ease=`。關鍵影格路徑則使用其時間戳記與緩動控制柄。設定 `duration=` 可重新調整它們的時間。
