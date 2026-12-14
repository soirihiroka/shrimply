# Şekiller ve Simgeler

Çizgiler, yaylar, daireler ve kapalı şekiller çizmek için `Path` kullanın. Her parça bir önceki uç noktadan başlar. Bir çizgi, uç noktasını `to` ile belirtir. Bir yay, `center` ve `sweep` değerlerini belirtir. Geçerli noktadan merkeze olan uzaklık yarıçapı belirler. Pozitif açılar saat yönünde, negatif açılar saat yönünün tersine süpürür ve 360 derece tam bir daire oluşturur.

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

Açık bir yol varsayılan olarak 1pt kontur kullanır. Değiştirmek için `width` ayarlayın. Kapalı bir yol ilk ve son noktalarını birleştirir ve bir kontur genişliği ayarlamadığınız sürece kapalı alanı doldurur. `cap` için `"butt"` (varsayılan), `"round"` veya `"square"` kabul edilir. `join` için `"round"` (varsayılan), `"bevel"` veya `"miter"` kabul edilir.

Dolgu için [renkleri ve gradyanları](../types/colors.md), yolları hareket ettirmek veya ortaya çıkarmak için [animasyon yöntemlerini](../animation.md#animation-methods) kullanın. Düzen veya yuvarlatılmış köşeler de gerektiren dikdörtgen öğeler için `Box` kullanın.

## Simgeler

Yerleşik bir simge kümesinden çizim yapmak için `Icon` kullanın. Konturları dahil çizimi renklendirmek için `fill` veya gradyan yardımcılarını kullanın. Simgeler vektör yollarıdır ve sahneyle birlikte ölçeklenir.

```ebi-demo-open
<Box w-240 h-100 rounded-xl bg-dark4 flex-row items-center justify-center gap-20
    x_align={Align.Center} y_align={Align.Center}>
    <Icon name="document-open-symbolic" set="adw" w-40 fill="blue2"/>
    <Icon name="mail" set="fluent" variant="filled" w-40 fill="light1"/>
    <Icon name="star" set="material" variant="rounded" w-52 h-40
        bg-linear-to-br from-yellow1 to-orange3/>
</Box>
```

| `set` | Çizim | `variant` |
| --- | --- | --- |
| `adw` (varsayılan) | Adwaita ve GNOME Icon Development Kit | `symbolic` |
| `fluent` | Microsoft Fluent UI System Icons | `regular` (varsayılan), `filled`, `light` |
| `material` | Google Material Symbols | `outlined` (varsayılan), `rounded`, `sharp`, `outlined-filled`, `rounded-filled`, `sharp-filled` |

Adwaita adları isteğe bağlı `-symbolic` sonekini kabul eder. Fluent ve Material; `mail`, `arrow_left` ve `calendar_month` gibi adlar kullanır. Kullanılabilirlik simgeye ve varyanta göre değişir. API, yol tabanlı çizimleri destekler ve gömülü görüntüler veya SVG efektleri gerektiren simgeler için hata bildirir.

Bir simge varsayılan olarak kaynak boyutunu alır. Orantılı olarak boyutlandırmak için `width` veya `height` ayarlayın. Her ikisi de ayarlanırsa, çizim çerçevenin içinde ortalanır ve en-boy oranını korur. Simgeler; opaklık, döndürme ve ölçek dahil olmak üzere olağan öğe düzeni ve animasyon özelliklerini kabul eder. Ayrıca `Icon("search", set = "material", width = 24pt, fill = Color("blue2"))` çağrısını da kullanabilirsiniz.
