# 形狀與圖示

使用 `Path` 可繪製線段、弧線、圓形與封閉形狀。每個區段皆從前一個端點開始。線段以 `to` 指定其終點；弧線則指定 `center` 與 `sweep`，由目前點位到圓心的距離決定半徑。正角度為順時針掃掠，負角度為逆時針掃掠，360 度則構成完整圓形。

```ebi-demo-open
Path(start = [-52pt, -24pt], segments = [
    {to = [0pt, -24pt]},
    {center = [0pt, 0pt], sweep = 90deg},
    {to = [24pt, 32pt]},
], width = 6pt, cap = "round", fill = Color("blue2"))

Path(position = [95pt, 0pt], start = [24pt, 0pt],
    segments = [{center = [0pt, 0pt], sweep = 360deg}],
    closed = true, fill = Color("purple3"))
```

開放路徑預設使用 1pt 筆畫，設定 `width` 可變更其粗細。封閉路徑會連接起點與終點並填滿內部區域，除非你設定了筆畫寬度。`cap` 接受 `"butt"`（預設）、`"round"` 或 `"square"`；`join` 接受 `"round"`（預設）、`"bevel"` 或 `"miter"`。

使用[顏色與漸層](../types/colors.md)進行填色，並使用[動畫方法](../animation.md#animation-methods)移動或顯示路徑。若矩形元素還需要版面配置或圓角，請使用 `Box`。

## 圖示

使用 `Icon` 可從內建圖示集繪製圖示。使用 `fill` 或漸層工具程式可為圖稿（包含其筆畫）著色。圖示為向量路徑，會隨場景一同縮放。

```ebi-demo-open
<Box w-240 h-100 rounded-xl bg-dark4 flex-row items-center justify-center gap-20
    x_align={Align.Center} y_align={Align.Center}>
    <Icon name="document-open-symbolic" set="adw" w-40 fill="blue2"/>
    <Icon name="mail" set="fluent" variant="filled" w-40 fill="light1"/>
    <Icon name="star" set="material" variant="rounded" w-52 h-40
        bg-linear-to-br from-yellow1 to-orange3/>
</Box>
```

| `set` | 圖稿來源 | `variant` |
| --- | --- | --- |
| `adw`（預設） | Adwaita 與 GNOME Icon Development Kit | `symbolic` |
| `fluent` | Microsoft Fluent UI System Icons | `regular`（預設）、`filled`、`light` |
| `material` | Google Material Symbols | `outlined`（預設）、`rounded`、`sharp`、`outlined-filled`、`rounded-filled`、`sharp-filled` |

Adwaita 名稱接受選用的 `-symbolic` 後綴。Fluent 與 Material 則使用如 `mail`、`arrow_left` 與 `calendar_month` 等名稱。實際可用性依圖示與變體而異。此 API 支援基於路徑的圖稿，若圖示需要內嵌圖片或 SVG 特效，則會回報錯誤。

圖示預設採用其來源尺寸。設定 `width` 或 `height` 可依比例調整大小；若同時設定兩者，圖稿會於框架內置中並維持長寬比。圖示支援常見的元素版面配置與動畫屬性，包含不透明度、旋轉與縮放。你也可以呼叫 `Icon("search", set = "material", width = 24pt, fill = Color("blue2"))`。
