# リップシンク

`mouth()` は、[Rhubarb Lip Sync](https://github.com/DanielSWolf/rhubarb-lip-sync#mouth-shapes) の口形状を使ってキャラクターの口を音声に合わせます。

## 式での口の形の使用

`mouth()` は現在時刻のマスターミックスを使用します。`mouth([1])` はオーディオトラック 1 を使用します。`mouth([0, 2])` はそれらのトラックを使用します。

結果は次のいずれかの形状になります。

| 形状 | 例 | 用途 |
| --- | --- | --- |
| `A` | <img src="../img/rhubarb/lisa-A.svg" alt="唇を閉じた Rhubarb の口形状 A" width="140"> | M、B、P の音に対応する閉じた口。 |
| `B` | <img src="../img/rhubarb/lisa-B.svg" alt="歯を噛み合わせた Rhubarb の口形状 B" width="140"> | 歯を噛み合わせてわずかに開いた口。ほとんどの子音や「ee」などの音に使用します。 |
| `C` | <img src="../img/rhubarb/lisa-C.svg" alt="適度に開いた Rhubarb の口形状 C" width="140"> | 「eh」や「ae」などの母音に対応する開いた口。 |
| `D` | <img src="../img/rhubarb/lisa-D.svg" alt="大きく開いた Rhubarb の口形状 D" width="140"> | 「aa」などの母音に対応する大きく開いた口。 |
| `E` | <img src="../img/rhubarb/lisa-E.svg" alt="わずかに丸めた Rhubarb の口形状 E" width="140"> | 「off」や「bird」などの音に対応するわずかに丸めた口。 |
| `F` | <img src="../img/rhubarb/lisa-F.svg" alt="唇をすぼめた Rhubarb の口形状 F" width="140"> | 「you」「show」「way」などの音に対応するすぼめた唇。 |
| `G` | <img src="../img/rhubarb/lisa-G.svg" alt="上の歯が下唇に触れている Rhubarb の口形状 G" width="140"> | F や V の音に対応する、上の歯が下唇に触れる口。 |
| `H` | <img src="../img/rhubarb/lisa-H.svg" alt="舌が上の歯の後ろにある Rhubarb の口形状 H" width="140"> | 長い L の音に対応する、上の歯の後ろに舌を持ち上げた口。 |
| `X` | <img src="../img/rhubarb/lisa-X.svg" alt="力を抜いて唇を閉じた Rhubarb の口形状 X" width="140"> | 発話の休止時に使用するリラックスした待機状態。 |

`A` から `F` は基本形状です。`G`、`H`、`X` は拡張形状であり、キャラクターのアートワークが対応している場合にアニメーションをより自然にできます。

`match` を使って口の形をプロパティ値にマッピングします。`_` ケースは残りの形状をカバーします。

```ebi
match mouth() {
    case "A" { return 0 }
    case "B" { return 1 }
    case _ { return 2 }
}
```

プレビューの解析中は、`mouth()` は読み込み中であることを報告します。書き出しは解析が完了するまで待機します。

口形状のイラスト制作：Daniel Wolf
