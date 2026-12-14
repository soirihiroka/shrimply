# Tex

`Tex`, bir Box içinde matematik ifadelerini dizer. [RaTeX](https://github.com/erweixin/RaTeX) kullanır
ve [KaTeX söz dizimini](https://katex.org/docs/supported) destekler.

```ebi-demo-open
let equation = <Tex font_size={24pt} x_align={Align.Center} y_align={Align.Center}>
    \mathbf{A} = \begin{pmatrix} x^2 & \alpha \\ \beta & \frac{1}{2} \end{pmatrix}
</Tex>
equation.write(duration=750ms)
equation.select(part=r"\\alpha", color=Color("blue2"), duration=350ms)
wait(350ms)
equation.edit(r"\\sqrt{y_1}", part=r"\\alpha", duration=900ms)
wait(650ms)
```

Çok satırlı matematik ifadeleri için düz işaretleme gövdesi kullanın. Ebi dizelerinde
süslü parantezleri korumak için dizenin başına `r` ekleyin ve `Tex(r"\\sum_{i=1}^n i")`
örneğinde olduğu gibi her LaTeX ters eğik çizgisi için iki ters eğik çizgi yazın.
Ebi varsayılan olarak görüntüleme (display) stilini kullanır. Tek dolar işaretleri
veya `\(…\)` satır içi stili seçer. Satır içi stili açıkça ayarlamak için
`display=false` kullanın. `font_size` matematik boyutunu, `color` formülün mürekkep
rengini ve `fill` ise Box arka planını ayarlar. Dolgu ve hizalama gibi Box seçenekleri
tüm formüle uygulanır.

`font` değerini `"math"` (varsayılan), `"serif"`, `"sans-serif"` veya `"monospace"`
olarak ayarlayın. `font_weight`, normal için `400` ve kalın için `700` olmak üzere
paketteki en yakın kalınlığı seçer. Bu ayarlar stilsiz matematik gliflerine uygulanır.
Kapsanmayan semboller standart matematik yazı tipini kullanır ve paketteki eş aralıklı
yazı tipinin tek bir kalınlığı vardır. Tek tek sembollere stil vermek için `\mathcal{F}`
ve `\mathbb{R}` gibi komutlar kullanın.

Bir matematik parçasını vurgulamak için `.select(part=...)`, vurguyu temizlemek için
`.select()` kullanın. Formülün tamamını değiştirmek için `.edit(...)` içine yeni bir
formül verin veya tek bir parçayı değiştirmek için `part=` ekleyin. `occurrence=2`,
kaynak sırasına göre eşleşen ikinci parçayı hedefler. `x^2`, `\alpha` veya `\frac{1}{2}`
gibi tam bir parça seçin. Düzenlemeler, denklem yeniden akarken değişmeyen parçaları
bir arada tutar. Ayırıcılar formülle birlikte yeniden boyutlanır ve eski mürekkep
soluklaşıp kaybolduktan sonra yeni mürekkep belirir. Bir düzenleme işlemi seçimi temizler.
