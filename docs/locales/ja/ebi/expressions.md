# プロパティエクスプレッション

インスペクターのプロパティ横にあるコードボタンをクリックすると、[Ebi](syntax.md) を使ってプロパティを制御できます。エクスプレッションはプロパティの通常値またはキーフレーム補間された `value` を受け取り、現在のクリップ時間で評価され、最後の式が新しい値を返します。

```ebi
value + sin(t)
```

デスクトップ版でエクスプレッションを編集中にインライン AI 補完を使用する方法については、[GitHub Copilot 連携](../editor/integrations/copilot.md) を参照してください。

## エクスプレッションの記述

スクリプトで分岐する場合は `return` を使用します。条件式を囲む括弧は省略できます：

```ebi
if t < 1s {
    return value
} else if t < 2s {
    return value * 2
}
value * 3
```

値を選択するには `condition ? yes : no` を使用します。選択された分岐のみが実行されます：

```ebi
t < 1 ? 0 : 100
```

プロパティエクスプレッションでは、数値演算、リスト、型付き関数、ローカル変数、および[共有値](variables.md#sharing-values-between-clips)がサポートされています。シーンの構築、アニメーションのスケジューリング、リソースの読み込み、インポートには [Ebi シーン](elements.md)が必要です。

たとえば、この式を **Position** に設定します。**Signals** で **Gain** に目的の移動距離を設定し、**Level source** に `wave` などの数値エクスポートを選択します。ローカルのデフォルト値ではクリップが右に 25 ピクセル移動します。他のエクスプレッションやシーンでは `offset` をソースとして利用できます。

```ebi
sig level = reflect(0.25)
let gain = reflect(100)
export sig offset = level * gain
value + [offset, 0]
```

キーフレーム設定された数値プロパティを変更せずに共有するには、1 行目に `export sig amount = value`、最終行に `value` と記述します。

## プロパティ値

* 数値は `value` と `x` を公開します。
* 2D および 3D ベクトルは、固定長の数値リストとして `value` を公開し、`x`、`y`、および（3D の場合は）`z` を提供します。同じサイズのリストを返してください。
* 色は `Color` と `0..1` の範囲のチャンネル `r`、`g`、`b`、`a` を公開します。`Rgb(r, g, b, alpha=0.5)` や `Hsv(120deg, 0.8, 1)` のような Ebi の色を返してください。
* 真偽値とテキストは `Bool` と `String` を返します。離散的な選択肢の場合は、そのオプションキーを文字列として返してください。

アニメーションされた位置にベクトルを直接加算する例：

```ebi
value + [0, sin(t * 4) * 20]
```

## プロジェクト値と時間

* `t` はクリップのエクスプレッション時間です（`time` と `local_t` はエイリアスです）。これらの値と `duration` は Ebi の正確な `Duration` 型を使用しており、`Number` として使用すると秒に変換されます。
* `fps` は正確な `Rate` 型を使用した実効フレームレートです。duration に `fps` を掛けるとフレーム数が得られます。
* `canvas_width` と `canvas_height` はプロジェクトキャンバスの寸法を返します。`media_width` と `media_height`（エイリアスは `source_width` / `source_height`）はソースの寸法を返し、取得できない場合はキャンバス寸法にフォールバックします。
* `seed` は現在のアイテムと時間に対する決定論的な整数です。

`frame_index(t, fps)` はその時間が含まれるフレームインデックスを返します。`timecode(frame, fps, drop_frame=false)` は非負のフレーム数を SMPTE タイムコードとしてフォーマットし、`timecode_parts` は `{hours, minutes, seconds, frames}` を返します：

```ebi
timecode(frame_index(t, fps), fps, drop_frame=true)
```

## 数学関数とオーディオ

`sin`、`cos`、`tan` はラジアンまたは `45deg` のような角度を受け取ります。`lerp(a, b, progress)` は数値または同じ長さの数値リストを補間します。`trunc` は数値の小数部分を切り捨てます。

`random()` は `[-1, 1)` の範囲で決定論的なサンプルを返します。`shake()` は現在の時間における滑らかなノイズを生成します。無次元の位相を渡して変化の速さを制御し、軸ごとに独立させるには異なるシードを渡します：

```ebi
let phase = t * 8
value + [shake(phase, 0), shake(phase, 1)] * 12
```

`vol()` はオーディオミックス全体の現在のピーク振幅を `0..1` の範囲で返します。`vol([0, 2])` は 0 始まりのインデックスでオーディオトラックを選択します。`mouth()` と `mouth([0, 2])` も同じトラック選択ルールに従います。詳しくは [リップシンク](lip-sync.md) を参照してください。

## エラー

エクスプレッションが空、無効、実行失敗、または誤った型を返した場合、Shrimply はプロパティの通常値またはキーフレーム補間値にフォールバックします。
