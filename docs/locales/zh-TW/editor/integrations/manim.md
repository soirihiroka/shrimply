# Manim

Shrimply 可以將 [3b1b Manim](https://github.com/3b1b/manim) 場景放上時間軸。該場景會以專案的畫布大小與影格率進行算繪，並具有透明背景。

Manim 檔案在執行前需要經過核准。請參閱[來源信任](../integrations.md#source-trust)。

Manim 場景僅適用於本機桌面專案，不相容於共享的 [Project Server](../../servers/project-server.md) 專案或[網頁版編輯器](../web.md)。由於 Manim 會直接針對本機檔案執行 Python，並可能匯入同層模組或外部資產，請先將 Manim 場景算繪為媒體檔案，再加入共享專案。

## 建立場景

Shrimply 使用固定版本的 ManimGL。在 Windows 與 Flatpak 上，首次開啟 Manim 場景時，Shrimply 會下載 Manim 環境並快取以供離線使用。Windows 在可用時會優先使用來自 `UV` 環境變數或 `PATH` 中的 `uv`；否則 Shrimply 會下載並驗證 `uv.exe`，將其保存在 `%LOCALAPPDATA%\Shrimply\uv`。

場景檔案需匯入 `manimlib` 並定義至少一個 `Scene` 子類別。

```python
from manimlib import *


class HelloShrimply(Scene):
    def construct(self):
        square = Square()
        circle = Circle()
        circle.set_fill(BLUE, opacity=0.5)

        self.play(ShowCreation(square))
        self.wait()
        self.play(ReplacementTransform(square, circle))
        self.wait()
```

場景中的 `play` 與 `wait` 呼叫會決定其長度。場景載入後，Shrimply 會將時間軸項目更新為該長度。沒有呼叫 `play` 或 `wait` 的場景則會成為單張靜態影格。

## 匯入與編輯場景

透過 **匯入媒體…** 將 `.py` 檔案匯入影片軌道，或直接將其拖曳至時間軸上。選取該項目即可在檢查器中開啟其 Manim 控制項。

如果檔案中定義了多個場景類別，可使用 **場景** 控制項選擇其中一個。切換場景會清除先前所選場景的參數值。**抗鋸齒** 可平滑邊緣，但需要較長的算繪時間。

編輯 Python 原始碼後，點擊 Manim 檢查器中的重新載入按鈕，即可重新建置場景並更新其場景清單與參數。Python 錯誤也會顯示在同一個檢查器中。

## 在檢查器中公開參數

`shrimply_manim` 會將 Python 值轉換為檢查器控制項。每次呼叫都會回傳在 Shrimply 中設定的值，若尚未設定則回傳預設值。Shrimply 會在載入場景時提供 `shrimply_manim`，它並非上游 Manim 的一部分。

請在 `construct` 內呼叫這些函式，讓每個場景只公開自己的控制項：

```python
from fractions import Fraction

from manimlib import *
from shrimply_manim import use_color, use_fraction, use_float, use_option


class ReflectedScene(Scene):
    def construct(self):
        radius = use_float(
            1.0,
            min=0.25,
            max=3.0,
            step=0.25,
            key="radius",
            label="Radius",
        )
        color = use_color("blue3", key="color", label="Color")
        entrance = use_option(
            ["Draw", "Fade"],
            key="entrance",
            label="Entrance",
        )
        hold = use_fraction(
            Fraction(1, 2),
            key="hold",
            label="Hold time",
        )

        circle = Circle(radius=radius)
        circle.set_fill(color, opacity=0.5)
        if entrance == "Draw":
            self.play(ShowCreation(circle))
        else:
            self.play(FadeIn(circle))
        self.wait(hold)
```

### 可用的控制項

| 函式 | 檢查器控制項 | 實用選項 |
| --- | --- | --- |
| `use_int(default=0)` | 整數欄位 | `min`、`max` 與正數 `step` |
| `use_float(default=0.0)` | 小數欄位 | `min`、`max` 與正數 `step` |
| `use_fraction(default=Fraction(0))` | 精確小數欄位 | 用於時間長度及其他應保持精確的數值 |
| `use_color(default="blue3")` | 顏色選擇器 | `#RRGGBB` 色碼，或 `blue1` 至 `blue5` 的 Adwaita 顏色（green、yellow、orange、red、purple、brown、light 與 dark 亦同） |
| `use_option(options, default=None)` | 選項選單 | 由不重複字串組成的非空序列；若省略 `default` 則以第一項作為預設值 |
| `use_bool(default=False)` | 開關 | `True` 或 `False` |
| `use_string(default="")` | 單行文字欄位 | 任何字串 |

每個函式也接受僅限關鍵字的 `key` 與 `label` 引數。`label` 是顯示在檢查器中的名稱；`key` 則是用來將數值儲存在專案中的穩定識別碼。

### 參數指南

* 請為每個參數指定明確且唯一的 `key`。自動產生的 key 會依據呼叫順序決定，因此新增或移動參數可能會導致已儲存的數值對應到錯誤的控制項。
* 請保持呼叫不帶條件且順序穩定，這樣在另一個參數變更時，檢查器中的項目位置才會保持固定。
* 請將 key 的型別視為固定不變。若型別變更，請選取新的 key 或在檢查器中重設該參數。
* 位於模組層級（包含場景匯入的同層模組中）的參數會顯示在檔案中的每一個場景上。專屬於特定場景的數值應放在 `construct` 中。
