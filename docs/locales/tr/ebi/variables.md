# Değişkenler

```ebi-demo-open
mut level = 0.25
let track_width = 252pt
sig bar_width = track_width * level
sig diameter = 32pt + 88pt * level
sig angle = 180deg * level

<Box flex-col items-center gap-12 x_align={Align.Center} y_align={Align.Center}>
    <Box width={track_width} h-120>
        <Box absolute width={diameter} height={diameter} rounded-full bg-green3
            position={[-25%, 0%]} x_align={Align.Center} y_align={Align.Center} />
        <Box absolute w-84 h-54 rounded-6 bg-orange2 rotation={angle}
            position={[25%, 0%]} x_align={Align.Center} y_align={Align.Center} />
    </Box>
    <Text font_size={36pt} font_weight={650} fill="light1">{level:.0%}</Text>
    <Box width={track_width} h-8 rounded-full bg-dark3>
        <Box absolute width={bar_width} h-full rounded-full bg-blue3
            x_align={Align.Start} y_align={Align.Center} />
    </Box>
</Box>

animate(level, to=0.9, duration=1.4s, ease="smootherstep")
animate(level, to=0.25, duration=1.4s, ease="smootherstep")
```


## Bağlamalar ve tepkisellik

Ebi üç bağlama biçimine sahiptir:

- `let`, bir değerin o anki durumunun değişmez bir anlık görüntüsünü yakalar.
- `mut`, yeniden atayabileceğiniz veya `animate(...)` ile sürebileceğiniz
  değişebilir bir girdi oluşturur.
- `sig`, diğer girdilerden türetilen ve bu girdiler değiştiğinde otomatik
  olarak güncellenen tepkisel bir sinyal tanımlar.

Standart adlar korumalıdır ve kapsayan bir bağlamayı gölgelemek hatadır.

Öğe öznitelikleri canlı ifadeleri korur. Canlı bir bağımlılık yerine anlık
bir görüntüye ihtiyaç duyduğunuzda `let saved = level` kullanın. Sinyal
ifadeleri saf olmalıdır ve iki animasyon aynı anda aynı `mut` girdisine
yazamaz.

Fonksiyonlarda canlı sinyal geçme ve döndürme için
[Sinyal parametreleri ve dönüş değerleri](functions.md#signal-parameters-and-returns)
bölümüne bakın. Anahtar kareli sinyal animasyonu için
[Eğriler](types/curves.md) sayfasına bakın.

## Yansıtılan girdiler

`reflect(default, key=..., label=...)`, değerlerin Shrimply denetçisinde,
tarayıcı oyun alanında veya [CLI](cli.md#reflected-input-overrides) üzerinden
ayarlanabilmesi için modül kapsamında türlenmiş bir çalışma zamanı girdisini
dışa açar:

```ebi-demo
let title = reflect("Opening titles")
let accent = reflect(Color("blue3"), key="palette.accent", label="Accent Color")
let max_lines: Option<Number> = reflect(None)
let opacity: Percent<0%, 100%, 5%> = reflect(50%)
let style = { fill=reflect(Color("light1")), radius=reflect(12pt) }
{title=title, colors=[accent, style.fill], max_lines=max_lines, opacity=opacity, style=style}
```


### Sınırlı sayısal ve birim türleri

`Percent<0%, 100%, 5%>`, sırasıyla kapsayıcı bir minimum, kapsayıcı bir
maksimum ve bir denetçi kontrol adımını bildirir. Her üç argüman da temel
türün birimini kullanır—örneğin, oynatma hızı için `Number<0.25, 3, 0.05>`
veya gecikme için `Duration<0s, 2s, 50ms>`. `53%` gibi açık bir değer sınırlar
içinde hala geçerlidir ve Ebi hem varsayılanlar hem de geçersiz kılmalar
üzerinde sınırları denetler.

Argümanları bağımsız olarak ayarlamak için herhangi birini adlandırın.
Örneğin, `Length<step=1pt>` uzunluğu sınırsız bırakır ve denetçi kontrolüne
1 pt artış verir. `Length<12pt, step=1pt>` ayrıca bir minimum belirler.
Atlanan sınırlar ve artışlar temel türün ayarlarını kullanır.

### Yansıtma kuralları

- Varsayılan anahtarlar `relative/file.ebi::variable_name` şeklindedir
  (ayrıca `style.fill` gibi iç içe alan yolları). Değişken yeniden
  adlandırmalarında kayıtlı geçersiz kılmaları kararlı tutmak için açık bir
  `key="..."` ayarlayın; yinelenen anahtarlar başarısız olur.
- `reflect`, yardımcı işlevlerin, döngülerin ve dallanmaların dışında, modül kapsamında bir kez yürütülmelidir. Bir `sig` bildiriminde başlatıcının tamamı olmalıdır; hesaplamaları ayrı bir sinyale koyun.

### Klipler arasında değer paylaşımı

Shrimply'de `let gain = reflect(100)` klibe düzenlenebilir bir sabit verir. Girdinin bir bağlantıyı da kabul etmesi gerektiğinde `sig level = reflect(0.25)` kullanın. Varsayılan değer, siz onu geçersiz kılana veya bir kaynak bağlayana kadar yerel değeri sağlar.

Değerini diğer kliplere sunmak için üst düzey bir `let` veya `sig` bildiriminin başına `export` ekleyin. Örneğin bu sahne, değişen bir sayı ve düzenlenebilir bir renk dışa aktarır.

```ebi
export let accent = reflect(Color("red"))
mut progress = 0
export sig wave = progress * 0.5
<Box w-100 h-100 fill={accent} opacity={wave}/>
animate(progress, to=1, duration=2s)
```

Alıcı klibin **Signals** denetçisinde, girdinin **source** menüsünden uyumlu bir dışa aktarım seçin. Menü, aynı sekans içindeki sahneleri ve [özellik ifadelerini](expressions.md) listeler ve döngü oluşturacak bağlantıları hariç tutar. Shrimply, kaynak klibin kendi saatini kullanarak geçerli sekans zamanında kaynağı örnekler. Bağlantıyı kesmek ve yerel değerinizi geri almak için **Local** seçeneğini seçin. Eksik bir dışa aktarım, bağlantıyı kesene veya yerine başka bir kaynak seçene kadar **Unavailable** olarak görünür.
