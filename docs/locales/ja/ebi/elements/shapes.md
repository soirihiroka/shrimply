# 図形とアイコン

## ベクターパス

ポリライン、円弧、閉じたベクター図形を描くには `Path` を使用します。各セグメントは前のセグメントの終点から始まります。`{to = [x, y]}` は直線を描き、`{center = [cx, cy], sweep = angle}` は `center` を中心に円弧を描きます（正の角度は時計回り、`360deg` で完全な円を描きます）。

```ebi-demo-open
mut head = 0.25

Path(start=[-110pt, -24pt], segments=[
    {to=[-58pt, -24pt]},
    {center=[-58pt, 0pt], sweep=90deg},
    {to=[-34pt, 32pt]},
], width=6pt, cap="round", fill=Color("blue2"))

Path(position=[18pt, 0pt], start=[26pt, 0pt],
    segments=[{center=[0pt, 0pt], sweep=360deg}],
    closed=true, fill=Color("purple3"))

Path(position=[102pt, 0pt], start=[28pt, 0pt],
    segments=[{center=[0pt, 0pt], sweep=360deg}],
    closed=true, width=5pt, cap="round", progress=head, span=0.35, fill=Color("orange3"))

animate(head, to=1, duration=1.8s, ease="linear")
```

- 開いたパスはデフォルトで `1pt` のストローク（`width=1pt`）になります。閉じたパス（`closed=true`）は終点を `start` に戻して結び、明示的にストローク幅 `width` を指定しない限り内側を塗りつぶします。
- `cap` には `"butt"`（デフォルト）、`"round"`、`"square"` を、`join` には `"round"`（デフォルト）、`"bevel"`、`"miter"` を指定できます。
- ストローク描画された任意の `Path` では、`progress`（`0..1`、デフォルト `1`）で先端位置をパス長の割合として指定し、`span`（`0..1`、デフォルト `1`）でその後に続く可視軌跡の長さを制限できます。
- パスは[色や線形グラデーション](../graphics.md)でスタイル設定し、`create()`、`write()`、`transform_to(...)` などの[アニメーションメソッド](../animation.md#animation-methods)でアニメーションできます。2D マッピング関数で座標グリッドやポリラインを変形するには、[変形可能なグリッドとパス](../charts/functions-and-data.md#deformable-grids-and-paths)を参照してください。

## 運動軌跡

`TracedPath(marker, window=850ms)` は、`marker.position` の直近 `window` 分（デフォルト `1s`）をたどるシーク可能な軌跡を描画します。マーカーを上に描画するには、軌跡の後に `marker` をマウントします。

```ebi-scene
../scenes/traced_path.ebi
```

- マーカーを中央揃え（`x_align={Align.Center}`、`y_align={Align.Center}`）にし、`position` にポイント座標を指定したうえで、両方の要素をトップレベルまたは固定サイズの単一の `Box` 内に配置し、マーカーに `absolute` を付与します（どちらもライブ `sig` リストの外に置いてください）。
- 急なカーブには `samples`（デフォルト `64`）を増やし、`width`、`fill`、`opacity`、`cap`、`join` でストロークのスタイルを調整します。

## アイコン

Ebi に同梱されているアイコンカタログからスケーラブルなベクターアートワークを描画するには `Icon` を使用し、`fill` または[グラデーションユーティリティ](../graphics.md#linear-gradients)で着色します。

```ebi-demo-open
<Box w-240 h-100 rounded-xl bg-dark4 flex-row items-center justify-center gap-20
    x_align={Align.Center} y_align={Align.Center}>
    <Icon name="document-open-symbolic" set="adw" w-40 fill="blue2"/>
    <Icon name="mail" set="fluent" variant="filled" w-40 fill="light1"/>
    <Icon name="star" set="material" variant="rounded" w-52 h-40
        bg-linear-to-br from-yellow1 to-orange3/>
</Box>
```

| `set` | カタログ | `variant` |
| --- | --- | --- |
| `"adw"`（デフォルト） | Adwaita および GNOME Icon Development Kit | `"symbolic"`（`name` の `-symbolic` 接尾辞は省略可） |
| `"fluent"` | Microsoft Fluent UI System Icons | `"regular"`（デフォルト）、`"filled"`、`"light"` |
| `"material"` | Google Material Symbols | `"outlined"`（デフォルト）、`"rounded"`、`"sharp"`、`"outlined-filled"`、`"rounded-filled"`、`"sharp-filled"` |

片方の寸法（`width` または `height`）を指定すると縦横比を保って拡大縮小され、両方を指定すると縦横比を維持したままそのボックス内の中央に配置されます。`Icon("search", set="material", width=24pt, fill=Color("blue2"))` のように関数呼び出しも可能です。
