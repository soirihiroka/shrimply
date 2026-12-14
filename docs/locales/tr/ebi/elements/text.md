# Metin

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

Kaydırma kuralları değiştikçe panel daralmaya ve genişlemeye devam eder. *First* sonrasındaki boşluklara, *Second* öncesindeki satır sonuna ve uzun sözcüğün nereden bölündüğüne dikkat edin.

Üçlü tırnaklar satır sonlarını ve boşlukları korur. Dizenin her iki ucundaki boşluk karakterlerini kaldırmak için `.trim()` çağırın. Süslü parantezlerin düz metin olarak işlenmesini istediğinizde `r"""` kullanın.

## Bir kaydırma kuralı seçin

`Text`, `whitespace-normal` ile başlar. Metne veya üst `Box` öğesine bir yardımcı sınıf uygulayın ya da bir animasyon sırasında kuralı değiştirmek için `white_space={mode}` bağlamasını kullanın.

| Yardımcı sınıf | Boşluklar ve sekmeler | Açık satır sonları | Kutu kenarında kaydırma |
| --- | --- | --- | --- |
| `whitespace-normal` | Daralt | Daralt | Evet |
| `whitespace-pre-wrap` | Koru | Koru | Evet |
| `whitespace-pre-line` | Daralt | Koru | Evet |
| `whitespace-nowrap` | Daralt | Daralt | Hayır |
| `whitespace-pre` | Koru | Koru | Hayır |

Sabit bir genişlikten taşacak uzun bir sözcüğü bölmek için `wrap-anywhere` veya `wrap-break-word` kullanın. Taşmayı kırpmak için `overflow-x-hidden` kullanın. [Code](../code.md) varsayılan olarak `whitespace-pre` kullanır ve bir satır kaydırıldığında kaynak satır numaralarını korur.

## Bir yazı tipi seçin

Yazı tipi ailesini ve boyutunu seçmek için `font_size={24pt}` ve `font={Font(["sans-serif"])}` ayarlarını yapın.

Daha kalın metin için `font_weight={650}` ayarlayın. Kalınlık 1 ile 1000 arasında değişir ve varsayılanı 400'dür. Değişken yazı tipleri, adlandırılmış stilleri arasındaki kalınlıkları kullanabilir.
