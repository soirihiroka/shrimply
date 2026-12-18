# Şekiller ve Simgeler

## Vektör yolları

Çoklu doğrular, dairesel yaylar ve kapalı vektör şekilleri çizmek için `Path` kullanın. Her segment, önceki segmentin bittiği yerden başlar: `{to = [x, y]}` düz bir çizgi çizer ve `{center = [cx, cy], sweep = angle}` ise `center` etrafında bir yay tarar (pozitif açılar saat yönünde döner; `360deg` tam bir daire çizer).

```ebi-demo-open
mut turn = 0.25

let ribbon = Path(
    position = [-145pt, 0pt],
    start = [-38pt, 34pt],
    segments = [
        { to = [-38pt, -12pt] },
        { center = [-19pt, -12pt], sweep = 180deg },
        { to = [0pt, 12pt] },
        { center = [19pt, 12pt], sweep = -180deg },
        { to = [38pt, -34pt] },
    ],
    width = 6pt,
    cap = "round",
    fill = LinearGradient(
        angle = 35deg,
        stops = [{ offset = 0, color = Color("blue2") }, { offset = 1, color = Color("green2") }]
    )
)

let arch = Path(
    position = [0pt, 0pt],
    start = [-32pt, 34pt],
    segments = [
        { to = [-32pt, -2pt] },
        { center = [0pt, -2pt], sweep = 180deg },
        { to = [32pt, 34pt] },
    ],
    closed = true,
    fill = LinearGradient(
        angle = 135deg,
        stops = [{ offset = 0, color = Color("purple2") }, { offset = 1, color = Color("purple4") }]
    )
)

let track = Path(
    position = [145pt, 0pt],
    start = [0pt, -36pt],
    segments = [{ center = [0pt, 0pt], sweep = 360deg }],
    closed = true,
    width = 6pt,
    fill = Color("dark2")
)
let sweep = Path(
    position = [145pt, 0pt],
    start = [0pt, -36pt],
    segments = [{ center = [0pt, 0pt], sweep = 360deg }, { center = [0pt, 0pt], sweep = 120deg }],
    width = 6pt,
    cap = "round",
    progress = turn,
    span = 0.25,
    fill = Color("orange3")
)

arch
track
sweep
<Animation>
    <Animation flow="sequence">
        {ribbon.create(duration = 1s)}
        {wait(400ms)}
        {ribbon.uncreate(duration = 1s)}
    </Animation>
    <Animation flow="sequence">
        {arch.scale_to(1.12, duration = 1.2s, ease = "smootherstep")}
        {arch.scale_to(1, duration = 1.2s, ease = "smootherstep")}
    </Animation>
    {animate(turn, to = 1, duration = 2.4s, ease = "linear")}
</Animation>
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
mut folder_size = 56pt

let folder = <Icon
    name="document-open-symbolic"
    set="adw"
    width={folder_size}
    fill="blue2"
    position={[-135pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>
let mail = <Icon
    name="mail"
    set="fluent"
    variant="filled"
    w-56
    fill="light1"
    position={[0pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>
let star = <Icon
    name="star"
    set="material"
    variant="rounded"
    w-60
    bg-linear-to-br
    from-yellow1
    to-orange3
    position={[135pt, 0pt]}
    x_align={Align.Center}
    y_align={Align.Center}
/>

folder
mail
star

<Animation>
    <Animation flow="sequence">
        <Animation>
            {folder.shift([0pt, -28pt], duration = 700ms, ease = "smootherstep")}
            {folder.rotate_to(-14deg, duration = 700ms, ease = "smootherstep")}
            {animate(folder_size, to = 84pt, duration = 700ms, ease = "smootherstep")}
        </Animation>
        {wait(200ms)}
        <Animation>
            {folder.shift([0pt, 28pt], duration = 700ms, ease = "smootherstep")}
            {folder.rotate_to(0deg, duration = 700ms, ease = "smootherstep")}
            {animate(folder_size, to = 56pt, duration = 700ms, ease = "smootherstep")}
        </Animation>
    </Animation>
    <Animation flow="sequence" padding_start={250ms}>
        <Animation>
            {mail.shift([0pt, 24pt], duration = 450ms, ease = "smootherstep")}
            {mail.scale_to(0.85, duration = 450ms, ease = "smootherstep")}
        </Animation>
        <Animation>
            {mail.shift([0pt, -48pt], duration = 650ms, ease = "spring")}
            {mail.scale_to(1.32, duration = 650ms, ease = "spring")}
            {mail.fill_to(Color("green2"), duration = 650ms)}
        </Animation>
        <Animation>
            {mail.shift([0pt, 24pt], duration = 550ms, ease = "smootherstep")}
            {mail.scale_to(1, duration = 550ms, ease = "smootherstep")}
            {mail.fill_to(Color("light1"), duration = 550ms)}
        </Animation>
    </Animation>
    <Animation padding_start={450ms}>
        <Animation flow="sequence">
            <Animation>
                {star.shift([0pt, -26pt], duration = 750ms, ease = "smootherstep")}
                {star.scale_to(1.4, duration = 750ms, ease = "smootherstep")}
            </Animation>
            <Animation>
                {star.shift([0pt, 26pt], duration = 750ms, ease = "smootherstep")}
                {star.scale_to(1, duration = 750ms, ease = "smootherstep")}
            </Animation>
        </Animation>
        {star.rotate_to(360deg, duration = 1.5s, ease = "smootherstep")}
    </Animation>
</Animation>
```

| `set` | Katalog | `variant` |
| --- | --- | --- |
| `"adw"` (varsayılan) | Adwaita ve GNOME Icon Development Kit | `"symbolic"` (`name` üzerinde isteğe bağlı `-symbolic` soneki) |
| `"fluent"` | Microsoft Fluent UI System Icons | `"regular"` (varsayılan), `"filled"`, `"light"` |
| `"material"` | Google Material Symbols | `"outlined"` (varsayılan), `"rounded"`, `"sharp"`, `"outlined-filled"`, `"rounded-filled"`, `"sharp-filled"` |

Orantılı ölçeklemek için tek bir boyut (`width` veya `height`), en-boy oranını koruyarak simgeyi o kutunun içine ortalamak içinse her ikisini birden ayarlayın. Ayrıca `Icon("search", set="material", width=24pt, fill=Color("blue2"))` şeklinde de çağırabilirsiniz.
