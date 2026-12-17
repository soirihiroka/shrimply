# Şekiller ve Simgeler

## Vektör yolları

Çoklu doğrular, dairesel yaylar ve kapalı vektör şekilleri çizmek için `Path` kullanın. Her segment, önceki segmentin bittiği yerden başlar: `{to = [x, y]}` düz bir çizgi çizer ve `{center = [cx, cy], sweep = angle}` ise `center` etrafında bir yay tarar (pozitif açılar saat yönünde döner; `360deg` tam bir daire çizer).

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

- Açık yollar varsayılan olarak `1pt` kontur (`width=1pt`) kullanır. Kapalı yollar (`closed=true`), açıkça bir kontur kalınlığı (`width`) belirtmediğiniz sürece son noktayı tekrar `start` noktasına bağlar ve içini doldurur.
- `cap` değeri `"butt"` (varsayılan), `"round"` veya `"square"` kabul eder; `join` değeri `"round"` (varsayılan), `"bevel"` veya `"miter"` kabul eder.
- Konturlu herhangi bir `Path` üzerinde `progress` (`0..1`, varsayılan `1`) ön ucu yol uzunluğunun bir kesri olarak konumlandırır ve `span` (`0..1`, varsayılan `1`) arkasındaki görünür izi sınırlar.
- Yolları [renkler veya doğrusal gradyanlar](../graphics.md) ile stillendirin ve `create()`, `write()` ve `transform_to(...)` gibi [animasyon yöntemleri](../animation.md#animation-methods) ile canlandırın. Koordinat ızgaralarını ve çoklu doğruları bir 2B eşleme fonksiyonuyla büküp dönüştürmek için [Deforme edilebilir ızgaralar ve yollar](../charts/functions-and-data.md#deformable-grids-and-paths) bölümüne bakın.

## Hareket izleri

`TracedPath(marker, window=850ms)`, `marker.position` konumunun son `window` süresini (varsayılan `1s`) izleyen, zamanda atlanabilir bir iz çizer. Üstte çizilmesi için `marker` öğesini izden sonra yerleştirin:

```ebi-scene
../scenes/traced_path.ebi
```

- İşaretçiyi ortalayın (`x_align={Align.Center}`, `y_align={Align.Center}`), `position` için nokta koordinatları kullanın ve her iki öğeyi en üst düzeye ya da işaretçide `absolute` olacak şekilde sabit boyutlu tek bir `Box` içine yerleştirin (ikisini de canlı `sig` listelerinin dışında tutun).
- Daha keskin kıvrımlar için `samples` değerini (varsayılan `64`) artırın ve konturu `width`, `fill`, `opacity`, `cap` ve `join` ile stillendirin.

## Simgeler

Ebi'nin yerleşik simge kataloglarından ölçeklenebilir vektör çizimleri oluşturmak ve bunları `fill` veya [gradyan yardımcı sınıfları](../graphics.md#linear-gradients) ile renklendirmek için `Icon` kullanın:

```ebi-demo-open
<Box w-240 h-100 rounded-xl bg-dark4 flex-row items-center justify-center gap-20
    x_align={Align.Center} y_align={Align.Center}>
    <Icon name="document-open-symbolic" set="adw" w-40 fill="blue2"/>
    <Icon name="mail" set="fluent" variant="filled" w-40 fill="light1"/>
    <Icon name="star" set="material" variant="rounded" w-52 h-40
        bg-linear-to-br from-yellow1 to-orange3/>
</Box>
```

| `set` | Katalog | `variant` |
| --- | --- | --- |
| `"adw"` (varsayılan) | Adwaita ve GNOME Icon Development Kit | `"symbolic"` (`name` üzerinde isteğe bağlı `-symbolic` soneki) |
| `"fluent"` | Microsoft Fluent UI System Icons | `"regular"` (varsayılan), `"filled"`, `"light"` |
| `"material"` | Google Material Symbols | `"outlined"` (varsayılan), `"rounded"`, `"sharp"`, `"outlined-filled"`, `"rounded-filled"`, `"sharp-filled"` |

Orantılı ölçeklemek için tek bir boyut (`width` veya `height`), en-boy oranını koruyarak simgeyi o kutunun içine ortalamak içinse her ikisini birden ayarlayın. Ayrıca `Icon("search", set="material", width=24pt, fill=Color("blue2"))` şeklinde de çağırabilirsiniz.
