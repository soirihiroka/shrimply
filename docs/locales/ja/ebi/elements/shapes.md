# 図形とアイコン

直線、円弧、円、および閉じた図形を描画するには `Path` を使用します。各セグメントは前の終点から始まります。直線は `to` で終点を指定します。円弧は `center` と `sweep` を指定します。現在の点から中心までの距離が半径になります。正の角度は時計回り、負の角度は反時計回りにスイープし、360度で完全な円になります。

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

開いたパスはデフォルトで 1pt の線幅（ストローク）を使用します。変更するには `width` を設定します。閉じたパスは最初の点と最後の点を結び、線幅を設定しない限り囲まれた領域を塗りつぶします。`cap` には `"butt"`（デフォルト）、`"round"`、または `"square"` を指定できます。`join` には `"round"`（デフォルト）、`"bevel"`、または `"miter"` を指定できます。

塗りつぶしには[色とグラデーション](../types/colors.md)を、パスの移動や表示アニメーションには[アニメーションメソッド](../animation.md#animation-methods)を使用します。レイアウトや角丸も必要な長方形要素には `Box` を使用してください。

## アイコン

同梱されているアイコンセットから描画するには `Icon` を使用します。ストロークを含めたアートワークの着色には、`fill` またはグラデーションユーティリティを使用します。アイコンはベクターパスであり、シーンに合わせて拡大・縮小されます。

```ebi-demo-open
<Box w-240 h-100 rounded-xl bg-dark4 flex-row items-center justify-center gap-20
    x_align={Align.Center} y_align={Align.Center}>
    <Icon name="document-open-symbolic" set="adw" w-40 fill="blue2"/>
    <Icon name="mail" set="fluent" variant="filled" w-40 fill="light1"/>
    <Icon name="star" set="material" variant="rounded" w-52 h-40
        bg-linear-to-br from-yellow1 to-orange3/>
</Box>
```

| `set` | アートワーク | `variant` |
| --- | --- | --- |
| `adw`（デフォルト） | Adwaita および GNOME Icon Development Kit | `symbolic` |
| `fluent` | Microsoft Fluent UI System Icons | `regular`（デフォルト）, `filled`, `light` |
| `material` | Google Material Symbols | `outlined`（デフォルト）, `rounded`, `sharp`, `outlined-filled`, `rounded-filled`, `sharp-filled` |

Adwaitaの名前では、オプションの `-symbolic` サフィックスを使用できます。FluentとMaterialでは、`mail`、`arrow_left`、`calendar_month` のような名前を使用します。利用可否はアイコンとバリアントによって異なります。APIはパスベースのアートワークに対応しており、埋め込み画像やSVGエフェクトを必要とするアイコンに対してはエラーを報告します。

アイコンのデフォルトサイズは元のソースサイズです。比率を保ったままサイズを変更するには `width` または `height` を設定します。両方を設定すると、アートワークはアスペクト比を維持したままフレームの中央に配置されます。アイコンには、不透明度、回転、スケールなど、通常の要素のレイアウトおよびアニメーションプロパティを指定できます。`Icon("search", set = "material", width = 24pt, fill = Color("blue2"))` のように呼び出すこともできます。
