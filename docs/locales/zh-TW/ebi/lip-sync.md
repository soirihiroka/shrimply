# 唇形同步

`mouth()` 會使用來自 [Rhubarb Lip Sync](https://github.com/DanielSWolf/rhubarb-lip-sync#mouth-shapes) 的嘴型，將角色的嘴部動作與語音同步。

## 在運算式中使用嘴型

`mouth()` 使用目前時間點的主混音。`mouth([1])` 使用音訊軌道 1。`mouth([0, 2])` 則使用這些軌道。

結果會是以下其中一種形狀：

| 形狀 | 範例 | 用途 |
| --- | --- | --- |
| `A` | <img src="../img/rhubarb/lisa-A.svg" alt="Rhubarb 嘴型 A，雙唇閉合" width="140"> | 嘴唇閉合，用於 M、B 與 P 音。 |
| `B` | <img src="../img/rhubarb/lisa-B.svg" alt="Rhubarb 嘴型 B，牙齒咬合" width="140"> | 嘴部微張且牙齒咬合，用於多數子音及如「ee」的發音。 |
| `C` | <img src="../img/rhubarb/lisa-C.svg" alt="Rhubarb 嘴型 C，適度張開" width="140"> | 嘴部張開，用於如「eh」與「ae」等母音。 |
| `D` | <img src="../img/rhubarb/lisa-D.svg" alt="Rhubarb 嘴型 D，大幅張開" width="140"> | 嘴部大幅張開，用於如「aa」等母音。 |
| `E` | <img src="../img/rhubarb/lisa-E.svg" alt="Rhubarb 嘴型 E，微圓唇形" width="140"> | 嘴部微呈圓形，用於如「off」與「bird」的發音。 |
| `F` | <img src="../img/rhubarb/lisa-F.svg" alt="Rhubarb 嘴型 F，雙唇噘起" width="140"> | 雙唇噘起，用於如「you」、「show」與「way」的發音。 |
| `G` | <img src="../img/rhubarb/lisa-G.svg" alt="Rhubarb 嘴型 G，上排牙齒輕觸下唇" width="140"> | 上排牙齒輕觸下唇，用於 F 與 V 音。 |
| `H` | <img src="../img/rhubarb/lisa-H.svg" alt="Rhubarb 嘴型 H，舌尖抵住上排牙齒後方" width="140"> | 舌尖抬起抵住上排牙齒後方，用於較長的 L 音。 |
| `X` | <img src="../img/rhubarb/lisa-X.svg" alt="Rhubarb 嘴型 X，雙唇放鬆閉合" width="140"> | 放鬆的待機姿勢，用於語音中的停頓。 |

`A` 到 `F` 是基本形狀。當角色美術圖素支援時，`G`、`H` 與 `X` 是可提升動畫表現的延伸形狀。

使用 `match` 將嘴型對應至屬性值。`_` 分支涵蓋其餘形狀。

```ebi
match mouth() {
    case "A" { return 0 }
    case "B" { return 1 }
    case _ { return 2 }
}
```

預覽仍在分析期間，`mouth()` 會回報正在載入。匯出作業會等待分析完成後才進行。

嘴型插畫由 Daniel Wolf 繪製。
