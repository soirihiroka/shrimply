# Metin

`Text`, [Box yerleşimine](../layout.md) katılan ve animasyonlu içerik düzenlemelerini, yazı tipi değişimlerini ve görünür imleçleri destekleyen stilli, çok satırlı tipografi işler.

```ebi-demo-open
let sample = """
First   line.
Second line with several words.
AnExtraordinarilyLongWord
""".trim()

mut mode: "normal" | "pre-wrap" | "nowrap" | "pre-line" = "normal"
mut breaking: "normal" | "anywhere" = "normal"
mut panel_width = 300pt
let heading = <Text font_size={20pt} fill="blue2" position={[0pt,-90pt]}>{mode} · {breaking}</Text>
let panel = <Box width={panel_width} height={145pt} p-16 rounded-lg bg-card_bg_dark
    white_space={mode} overflow_wrap={breaking} overflow-x-hidden
    x_align={Align.Center} y_align={Align.Center}>
    <Text font_size={18pt} text={sample} />
</Box>
panel
heading

let resize = <Animation flow="sequence">
    {animate(panel_width, to=185pt, duration=1.4s, ease="smootherstep")}
    {animate(panel_width, to=300pt, duration=1.4s, ease="smootherstep")}
</Animation>

<Animation>
    {resize.repeat(3)}
    <Animation flow="sequence">
        {wait(800ms)}
        {animate(mode, to="pre-wrap", duration=0s)}
        {wait(1.6s)}
        {animate(breaking, to="anywhere", duration=0s)}
        {wait(1.2s)}
        {animate(mode, to="nowrap", duration=0s)}
        {wait(1.3s)}
        {animate(mode, to="pre-line", duration=0s)}
        {wait(1.5s)}
        {animate(mode, to="normal", duration=0s)}
        {animate(breaking, to="normal", duration=0s)}
    </Animation>
</Animation>
```


## Satır sarma ve boşluklar

`Text` varsayılan olarak `whitespace-normal` kullanır (buna karşılık [Kod](../code.md) varsayılan olarak `whitespace-pre` kullanır). Bir yardımcı sınıfı doğrudan `Text` öğesine uygulayın, kapsayan bir `Box` öğesinden devralın veya dinamik geçiş için `white_space={mode}` bağlamasını kullanın:

| Yardımcı sınıf | Boşluklar ve sekmeler | Açık satır sonları | Kutu kenarında sarma |
| --- | --- | --- | --- |
| `whitespace-normal` | Daralt | Daralt | Evet |
| `whitespace-pre-wrap` | Koru | Koru | Evet |
| `whitespace-pre-line` | Daralt | Koru | Evet |
| `whitespace-nowrap` | Daralt | Daralt | Hayır |
| `whitespace-pre` | Koru | Koru | Hayır |

Sabit bir genişliği aşan uzun sözcükleri bölmek için `wrap-anywhere` veya `wrap-break-word` (`overflow_wrap`), yatay taşmayı kırpmak için ise `overflow-x-hidden` ekleyin.

## Yazı tipleri ve kalınlıklar

- `Font(["Bricolage Grotesque", "sans-serif"])`, yüklü, yerleşik veya uzak Google Fonts yazı tiplerinden oluşan sıralı bir yedek listesi ya da göreli bir yazı tipi dosya yolu belirtir. `Text` varsayılan olarak `Font(["sans-serif"])`, [Kod](../code.md) ise varsayılan olarak `Font(["monospace"])` kullanır.
- `font_size={24pt}` (veya `text-sm`, `text-base`, `text-lg`, `text-xl`, `title`) ile `font_weight={650}` (`1` ile `1000` arası, varsayılan `400`; değişken yazı tipleri ara kalınlıkları pürüzsüzce enterpole eder) ayarlarını yapın.
- `fill="light1"`, `text-blue2` veya bir [doğrusal gradyan](../graphics.md#linear-gradients) ayarlayın.

## Metin düzenleme ve imleçler

Zaman çizelgesinde bir `Text` öğesinin dizesini veya `Font` değerini değiştirmek için `.edit(...)` kullanın ve 1 tabanlı `(row, column)` konumlarında bir veya daha fazla imleç göstermek için `TextCursor` değerleri ekleyin:

```ebi-demo-open
let line = <Text font_size={28pt} font_weight={650} fill="light1"
    x_align={Align.Center} y_align={Align.Center}>Draft cut</Text>
line
wait(450ms)
line.edit("Draft timeline", animation="type", duration=650ms)
wait(450ms)
line.edit("Final timeline", animation="morph", duration=650ms)
wait(500ms)
```

```ebi-signature
text.edit(
    text?: String,
    font?: Font,
    animation: "morph" | "type" = "morph",
    duration: Duration = 0s,
    ease: Easing = "spring"
): Animation

TextCursor(
    row: Number,
    column: Number,
    shape: "bar" | "block" = "bar",
    color?: Color,
    width?: Length,
    radius?: Length
): TextCursor
```

- `"type"` ortak ön eki korur, ilk farka kadar geri siler ve yeni karakterleri yazar.
- `"morph"` kalan karakterleri yeni konumlarına kaydırırken eklenen ve kaldırılan karakterleri soluklaştırarak geçirir.
- Yazı tiplerini yerinde değiştirmek için `text` olmadan `line.edit(font=new_font)` çağırın (veya metnin kendisi bir sinyalle sürülüyorsa `font={sig_font}` bağlamasını kullanın).
- `Text` veya [Kod](../code.md) üzerinde `cursors=[TextCursor(1, 1, shape="block", color=Color("#62a0ea66"))]` geçirin (`"bar"` bir ekleme noktasını işaretler; `"block"` karakter hücresini kaplar).
