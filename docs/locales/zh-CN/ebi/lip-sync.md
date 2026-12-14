# 口型同步

`mouth()` 使用 [Rhubarb Lip Sync](https://github.com/DanielSWolf/rhubarb-lip-sync#mouth-shapes) 的口型将角色嘴部动作与语音对齐。

## 在表达式中使用口型

`mouth()` 默认使用当前时间的主混音。`mouth([1])` 使用音频轨道 1。`mouth([0, 2])` 使用指定的这些轨道。

返回结果为以下口型之一：

| 口型 | 示例 | 用途 |
| --- | --- | --- |
| `A` | <img src="../img/rhubarb/lisa-A.svg" alt="Rhubarb 口型 A，双唇闭合" width="140"> | 闭口，用于 M、B 和 P 音。 |
| `B` | <img src="../img/rhubarb/lisa-B.svg" alt="Rhubarb 口型 B，牙齿咬合" width="140"> | 嘴唇微张、牙齿咬合，用于大多数辅音以及“ee”等发音。 |
| `C` | <img src="../img/rhubarb/lisa-C.svg" alt="Rhubarb 口型 C，嘴部微张" width="140"> | 张口，用于“eh”和“ae”等元音。 |
| `D` | <img src="../img/rhubarb/lisa-D.svg" alt="Rhubarb 口型 D，嘴部大张" width="140"> | 大张口，用于“aa”等元音。 |
| `E` | <img src="../img/rhubarb/lisa-E.svg" alt="Rhubarb 口型 E，嘴唇略微呈圆形" width="140"> | 嘴唇略微呈圆形，用于“off”和“bird”等发音。 |
| `F` | <img src="../img/rhubarb/lisa-F.svg" alt="Rhubarb 口型 F，嘴唇撅起" width="140"> | 嘴唇撅起，用于“you”、“show”和“way”等发音。 |
| `G` | <img src="../img/rhubarb/lisa-G.svg" alt="Rhubarb 口型 G，上齿轻触下唇" width="140"> | 上齿轻触下唇，用于 F 和 V 音。 |
| `H` | <img src="../img/rhubarb/lisa-H.svg" alt="Rhubarb 口型 H，舌尖抵住上齿后方" width="140"> | 舌尖抬起抵住上齿后方，用于长 L 音。 |
| `X` | <img src="../img/rhubarb/lisa-X.svg" alt="Rhubarb 口型 X，双唇自然放松闭合" width="140"> | 放松的静止状态，用于语音停顿期间。 |

`A` 到 `F` 为基础口型。`G`、`H` 和 `X` 为扩展口型，当角色素材支持时，它们可以进一步提升动画效果。

使用 `match` 将口型映射到属性值。`_` 分支用于匹配其余所有口型。

```ebi
match mouth() {
    case "A" { return 0 }
    case "B" { return 1 }
    case _ { return 2 }
}
```

当预览仍在分析中时，`mouth()` 会报告正在加载。导出会等待分析完成后再继续。

口型插图作者：Daniel Wolf。
