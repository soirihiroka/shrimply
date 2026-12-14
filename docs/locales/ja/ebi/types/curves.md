# カーブ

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

最初のキーの補間を `"hold"` に変更してみてください。ドットは次のキーまで最初の位置に留まります。`"linear"` は一定の速度で移動し、`"bezier"` はキーの間をイージングしながら移動します。

## キーフレーム値

`Curve<T>` は時間を数値スカラーまたは固定サイズの数値リストにマッピングします。

```ebi-signature
curve.sample(time: Duration): T
curve.at(progress: Number): T
curve.duration(): Duration
```

`sample` は正確なタイムスタンプを使用し、`at` は 0..1 の正規化された進行度を使用します。キー区間の外の値は最も近い端点の値を保持します。負の時間は失敗します。

`animate` は、`to=` とデュレーションの組み合わせ、または `curve=` のいずれかを取ります。カーブを指定した場合、デュレーションはデフォルトでその最後のタイムスタンプになり、明示的にデュレーションを指定するとリタイムされます。`ease` は `curve` と組み合わせることはできません。

## キーフレームの引数

`Keyframe(time: Duration, value: T, ...)` は `Curve(keys=[...])` で使用されるレコードを返します。すべてのキーは、一致する単位とリスト長を持っている必要があります。

| 引数 | 型 / デフォルト | 意味 |
| --- | --- | --- |
| `time` | `Duration`、必須 | タイムスタンプ。最初のキーはゼロで、以降の時刻は厳密に増加する必要があります。 |
| `value` | 数値スカラーまたは固定サイズの数値 List、必須 | キーにおける値。 |
| `interpolation` | `"bezier"`（デフォルト）、`"linear"`、`"hold"` | このキーを次のキーへどのようにつなぐか。 |
| `tangents` | `"auto_clamped"`（デフォルト）、`"auto"`、`"manual"` | オーバーシュート制限付きの自動ハンドル、制限なしの自動ハンドル、または手動ハンドル。 |
| `handle_in` / `handle_out` | 任意 `{time: Duration, value: T}` | このキーからのオフセット。入力側（in）の時刻は 0 以下、出力側（out）は 0 以上です。 |

Shrimply 内で編集するには、キーの List をリフレクト（reflect）します。カーブは 2〜4096 個のキー、最大 256 チャンネル、および 65,536 個のキー/チャンネルコンポーネントを許容します。有限デュレーションは最大 2 時間です。ハンドルは各セグメント内で順序が保たれている必要があります。

## 幾何パス

`Curve(points=[[0,0], [10,20], [30,20]])` はクロックを持たないパスを定義します。`at(progress)` はパスに沿った距離でサンプリングし、`direction(progress)` はその接線を返します。移動速度を制御するには、スカラーの進行度（progress）値をアニメーション化します。時間ベースの `sample`、`duration`、`animate(curve=...)` にはキーフレームが必要です。

`move_to` のターゲットとして 2D パスを渡します。その最初と最後の点が要素の開始位置と終了位置を設定します。各点には 2 つの `pt` 座標または 2 つのパーセンテージを使用し、全体を通して同じ単位を使用してください。

```ebi
let arc = Curve(points=[[-120pt, 80pt], [0pt, -75pt], [120pt, 80pt]])
marker.move_to(arc, duration=800ms)
```

幾何パスはデフォルトでリニアなタイミングを使用し、`ease=` を受け取ります。キーフレーム付きのパスは、そのタイムスタンプとイージングハンドルを使用します。リタイムするには `duration=` を設定してください。
