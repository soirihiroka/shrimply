# Animasyon

Ebi, animasyonları zaman içinde bir [Box](layout.md) öğesinin elemanları uzayda yerleştirdiği gibi düzenler. Bir `Animation`, alt öğelerini zamanlar. `gap`, `padding` ve `margin` özellikleri `250ms` gibi süreler alırken, şekiller konumları için yine nokta veya yüzde değerleri kullanır.

```ebi-demo-open
fn caption(x: Percent, title: String): Element {
    return <Text font_size={12pt} font_weight={650} fill="light1" position={[x, 37%]}
        x_align={Align.Center} y_align={Align.Center}>{title}</Text>
}

let rise = [0%, -44%]
let fall = [0%, 44%]

fn bob(item: Element, leg: Duration): Animation {
    return <Animation flow="sequence">
        {item.shift(rise, duration=leg, ease="smootherstep")}
        {item.shift(fall, duration=leg, ease="smootherstep")}
    </Animation>
}

fn square(x: Percent, color: Color): Element {
    return <Box w-32 h-32 rounded-6 fill={color} position={[x, 16%]}
        x_align={Align.Center} y_align={Align.Center} />
}

let blue = square(-33%, Color("blue3"))
let violet = square(-11%, Color("purple3"))
let orange = square(11%, Color("orange2"))
let green = square(33%, Color("green3"))

<Animation>
    {caption(-33%, "Parallel")}
    {caption(-11%, "Sequence")}
    {caption(11%, "Offset")}
    {caption(33%, "Repeat")}
    {blue}{violet}{orange}{green}
</Animation>

<Animation duration={3s}>
    <Animation flow="parallel">
        {bob(blue, 950ms)}
        {blue.rotate_to(180deg, duration=1.9s, ease="linear")}
    </Animation>
    <Animation flow="sequence" padding={150ms} gap={180ms}>
        {violet.shift(rise, duration=650ms, ease="smootherstep")}
        <Animation margin_start={150ms}>
            {violet.rotate_to(180deg, duration=650ms, ease="linear")}
        </Animation>
        {violet.shift(fall, duration=650ms, ease="smootherstep")}
    </Animation>
    <Animation position_mode="absolute" offset={750ms}>
        {bob(orange, 650ms)}
    </Animation>
    {bob(green, 350ms).repeat(4)}
</Animation>
```


## Akış ve boşluklandırma

| Denetim | Zaman çizelgesi üzerindeki etkisi |
| --- | --- |
| `flow="parallel"` | Varsayılan olarak alt öğeler birlikte çalışır. Her birinin kendi süresi vardır. Otomatik boyutlandırılan bir grup, akış içindeki en uzun aralığı ve kendi iç boşluğunu alır. |
| `flow="sequence"` | Alt öğeler sırayla oynatılır. Üst düzey animasyon deyimleri de sırayla oynatılır. |
| `gap` | Bir dizideki bitişik alt öğeler arasına süre ekler. |
| `stagger={150ms}` | Paralel akışta, her ardışık alt öğenin başlangıç gecikmesine 150ms ekler. Mutlak konumlu alt öğeler kendi zamanlamasını korur ve gecikmeye dahil edilmez. |
| `padding`, `padding_start`, `padding_end` | Bir grubun başında ve sonunda süre ayırır. `padding` her iki tarafı da ayarlar ve tarafa özel nitelikler bunu geçersiz kılabilir. |
| `margin`, `margin_start`, `margin_end` | Bir alt öğenin üst öğe akışındaki etrafında süre ayırır. `margin` her iki tarafı da ayarlar. |
| `wait(500ms)` | Alt öğe veya üst düzey deyim olarak açık bir duraklama ekler. |
| `wait_until("reveal", at=2s)` | Geçerli sahneyi Ebi kaynağının başlangıcından itibaren iki saniye dolana kadar bekletir. |


### Anlatımla senkronize etme

`wait_until` işlevini doğrudan giriş betiğinde, her benzersiz değişmez ad için bir kez kullanın. Bir işaret (cue), önceki animasyonun bitişinde veya sonrasında gelmelidir. Sonraki eylem işarette başlar; böylece daha önceki bir duraklamayı düzenlemek sonraki işaretleri belirlenen zamanlarında bırakır.

```ebi-scene
scenes/cues.ebi
```

Shrimply'de, ilgili klip için zamanını değiştirmek üzere bir adı Ebi klibinin alt kenarı boyunca sürükleyin. İşaretçi bir proje karesine oturur ve kullanılabilir duraklamalar içinde kalır. Tek bir düzenleme olarak kaydetmek için bırakın veya eski zamanını geri yüklemek için geri alın. Kenarlarda klip kırpma tutamaçları önceliklidir. Etiketler üst düzeydeki özgün geçişte görünür. Etiketler gösterilemeyecek kadar birbirine yakın olduğunda bile zamanı denetçide düzenleyebilirsiniz. CLI, `--set cue.reveal='"3/2s"'` gibi bir süre geçersiz kılmasını kabul eder.

## Sabit bir sürede çalışmayı hizalama

Bir gruba zaman penceresi vermek için `duration` değerini ayarlayın. İç boşluklar, aralıklar ve kenar boşluklarından sonra bu pencere içindeki artan süreyi dağıtmak için `justify` kullanın. Aşağıdaki her karenin yükselme, geri dönme hareketi ve üç saniyelik penceresi aynıdır.

```ebi-demo-open
type Alignment = "start" | "center" | "end" | "between" | "around" | "evenly"

fn compare(x: Percent, mode: Alignment): Animation {
    let tile = <Box w-22 h-22 rounded-5 bg-blue3 position={[x, 20%]}
        x_align={Align.Center} y_align={Align.Center} />
    return <Animation>
        <Text font_size={10pt} fill="light1" position={[x, 39%]}
            x_align={Align.Center} y_align={Align.Center}>{mode}</Text>
        {tile}
        <Animation flow="sequence" duration={3s} justify={mode}>
            {tile.shift([0%, -50%], duration=550ms, ease="smootherstep")}
            {tile.shift([0%, 50%], duration=550ms, ease="smootherstep")}
        </Animation>
    </Animation>
}

<Animation>
    {compare(-40%, "start")}
    {compare(-24%, "center")}
    {compare(-8%, "end")}
    {compare(8%, "between")}
    {compare(24%, "around")}
    {compare(40%, "evenly")}
</Animation>
```

- `start`, `center` ve `end` diziyi bir blok olarak yerleştirir. Paralel akışta `center` ve `end`, her alt öğeyi pencereye göre ayrı ayrı hizalar.
- `between` tüm artan süreyi hareketlerin arasına koyar; böylece o kare en uzun süreyi en üstte geçirir.
- `around` dış kenarlara hareketler arasındaki boşluğun yarısı kadar artan süre verir. `evenly` her boşluğa eşit pay verir.

## Bir grubu boyutlandırma, kaydırma ve kırpma

| Denetim | Zaman çizelgesi üzerindeki etkisi |
| --- | --- |
| `duration="auto"` | Varsayılan değerdir. Grubun akış içindeki alt öğelerini ölçer. |
| `duration="match_parent"` | İç boşluk ve alt öğenin kenar boşluklarından sonra kısıtlanmış üst öğenin içerik süresini kullanır. Üst öğeye sabit bir süre veya kendi üst öğesinden çözümlenen bir süre verin. |
| `offset` | Bir alt öğeyi zamanlanan başlangıcından daha erkene veya daha geçe kaydırır. Göreli bir alt öğe dizideki özgün yerini korur. |
| `position_mode="absolute"` | Bir alt öğeyi üst öğenin içerik başlangıcına artı kaydırma ve başlangıç kenar boşluğu kadar sonrasına yerleştirir. Üst öğenin akışında sıfır süre kaplar. |
| `overflow="hidden"` | Varsayılan değerdir. Alt öğe eylemlerini grubun penceresine göre kırpar. Kırpılan bir hareket, sınırda ulaştığı değeri korur. |
| `overflow="visible"` | Alt öğelerin, çevreleyen zaman sınırları içinde kalmak koşuluyla grubun penceresinin ötesinde çalışmaya devam etmesine izin verir. |


```ebi-demo-open
fn marker(x: Percent, color: Color): Element {
    return <Box w-30 h-30 rounded-6 fill={color} position={[x, 18%]}
        x_align={Align.Center} y_align={Align.Center} />
}

fn caption(x: Percent, title: String): Element {
    return <Text font_size={12pt} fill="light1" position={[x, 39%]}
        x_align={Align.Center} y_align={Align.Center}>{title}</Text>
}

let blue = marker(-33%, Color("blue3"))
let purple = marker(-11%, Color("purple3"))
let orange = marker(11%, Color("orange2"))
let green = marker(33%, Color("green3"))
let rise = [0%, -46%]
let fall = [0%, 46%]

fn round_trip(item: Element, clipping: "hidden" | "visible"): Animation {
    return <Animation flow="sequence" duration={1.5s} overflow={clipping}>
        {item.shift(rise, duration=1s, ease="linear")}
        {item.shift(fall, duration=1s, ease="linear")}
    </Animation>
}

<Animation>
    {caption(-33%, "Fill time")}
    {caption(-11%, "Start early")}
    {caption(11%, "Clip")}
    {caption(33%, "Overflow")}
    {blue}{purple}{orange}{green}
</Animation>

<Animation duration={3s} padding={250ms}>
    <Animation duration="match_parent" target={blue}>
        <MoveTo to={Curve(points=[[-33%, 18%], [-33%, -28%], [-33%, 18%]])}
            duration="match_parent" ease="linear" />
    </Animation>
    <Animation flow="sequence" padding_start={250ms} gap={150ms}>
        <Animation offset={-250ms}>
            {purple.shift(rise, duration=750ms, ease="linear")}
        </Animation>
        {purple.shift(fall, duration=750ms, ease="linear")}
    </Animation>
    {round_trip(orange, "hidden")}
    {round_trip(green, "visible")}
</Animation>
```

## Bir planı yeniden kullanma ve yineleme

Bir `Animation` öğesini bir değişkene atayın veya bir işlevden döndürün, ardından oynatılmasını istediğiniz yere yerleştirin. Demodaki `bob` bir dizi döndürür. `bob(green, 350ms).repeat(4)` bunu diğer nesnelerle birlikte dört kez oynatır. Çalışmaya devam eden pozitif, sonlu bir döngü için `.repeat(forever)` kullanın. Çevreleyen sabit bir pencere belirsiz süreli bir döngüyü kırpabilir. Geçerli kareyi süresiz olarak tutmak için `wait(forever)` kullanın.

## Animasyon yöntemleri

Bu yöntemleri bir öğe veya öğe listesi üzerinde çağırın. Bir eylem başladığında hedefini gösterir. Bir görseli daha erken göstermek için adını veya XML'ini doğrudan betiğe ya da bir `Animation` öğesinin alt öğesi olarak yerleştirin. Gerektiğinde `duration` ve `ease` ayarlayın. Varsayılan süre `300ms` değeridir. Hareket varsayılan olarak `"spring"`, soldurma, dolgu ve ortaya çıkarma ise varsayılan olarak `"smootherstep"` kullanır.

| Yöntem | Etki |
| --- | --- |
| `move_to([x, y])`, `shift([dx, dy])` | Bir konum ayarlar veya kaydırma ekler. Uzunluk veya yüzde değerleri kullanın. |
| `rotate_to(angle)`, `scale_to(number)` | Döndürür veya ölçekler. Bir `Box`, çözümlenmiş yerleşim dikdörtgeninin merkezi etrafında döner. |
| `transform_to(to)` | Alıcının kimliğini koruyarak bir şekli hedef şekle dönüştürür. |
| `transform_from_copy(from)` | Kaynağı yerinde bırakarak alıcıyı kaynağın bir kopyasından canlandırır. |
| `fill_to(color)` | Dolguyu değiştirir. |
| `fade_in()`, `fade_out()` | Opaklığı canlandırır. |
| `create()`, `uncreate()` | Vektör dış çizgisini çizer veya siler. |
| `write()`, `unwrite()` | Bir dış çizgiyi izleyip doldurur veya siler. |
| `grow_from_center()`, `shrink_to_center()` | Sabit boyutlu, ortalanmış, döndürülmemiş bir öğeyi ölçekler. |
| `expand_x(origin=50%)`, `stretch_x_to(number, origin=50%)` | Bir başlangıç noktasından yatay olarak ortaya çıkarır veya ölçekler. |
| `ripple(origin=[0.5, 0.5], tint=..., grain=1)` | Bir `Box` boyunca geçici bir basma dalgası oynatır (`[0, 0]` sol üstten `[1, 1]` sağ alta; varsayılan süre `825ms`). |

Bir [değiştirilebilir değişkeni](variables.md) değiştirmek için `animate(input, to=value, duration=1s)` kullanın. [Anahtar kareler](types/curves.md) boyunca canlandırma yapmak için `curve=` geçirin.

### XML animasyon etiketleri

Her öğe animasyon yönteminin ayrıca büyük harfle başlayan karşılık gelen bir etiketi vardır (`<MoveTo>`, `<Shift>`, `<RotateTo>`, `<ScaleTo>`, `<FadeIn>`, `<FadeOut>`, `<FillTo>`, `<Create>`, `<Write>`, `<TransformTo>` ve `<Ripple>` gibi); bu etiket, kendisini saran `<Animation target={...}>` grubundan `target={element}` özniteliğini devralır (yukarıdaki `duration="match_parent"` örneğinde olduğu gibi).

### Şekilleri dönüştürme

```ebi-scene
scenes/transform.ebi
```


Birden fazla şekli birlikte dönüştürmek için eşit uzunlukta listeler geçirin. Eşleştirme liste sırasını izler. `match_shapes=true` ile konum, döndürme, ölçek ve renk göz ardı edilerek özdeş yerel geometriler önce eşleştirilir; kalan şekiller sırayla eşleştirilir.

Sabit uzunluklara ve düz dolgulara sahip statik `Path` öğeleri veya boş `Box` öğeleri kullanın. Açık konturları açık konturlarla, kapalı konturları kapalı konturlarla ve dolgulu şekilleri dolgulu şekillerle eşleştirin. Her çift için aynı üst koordinatları, hizalamayı, kontur stilini, kenarlığı, efektleri, esnetmeyi ve ortaya çıkarmayı kullanın. Ortalanmış bir yol için her iki Box hizalamasını da `Align.Center` yapın. İç boşluk, kırpma ve materyalleri kapsayıcı bir Box üzerinde bırakın. Dönüşüm; şekil, konum, döndürme, ölçek, dolgu ve opaklığı birlikte denetler.

## Görsel denetimler

Ekran dışına çıkan bir öğeyi yakalamak için `assert(inside_canvas(card), at=1s)` kullanın. Diğer ilişkiler arasında `above`, `below`, `left_of`, `right_of`, `contains`, `overlaps`, `disjoint` ve `touches` yer alır. Örneğin, `always(one.above(two))` tüm animasyonu sınar.
