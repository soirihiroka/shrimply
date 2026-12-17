# Matematik

`Tex`, [KaTeX sözdizimi](https://katex.org/docs/supported) ile [RaTeX](https://github.com/erweixin/RaTeX) kullanarak bir [Box](../layout.md) içinde matematiksel gösterimleri dizer.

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

## Dizgi ve yazı tipleri

- Çok satırlı LaTeX ifadelerini doğrudan `<Tex>...</Tex>` öğesinin XML gövdesi olarak yazın. Bir dize ifadesi geçirirken süslü parantezlerin düz metin olarak kalması için ham dize (`r"..."`) kullanın ve `Tex(r"\\sum_{i=1}^n i")` örneğindeki gibi her LaTeX ters eğik çizgisini çift yazın.
- `Tex` varsayılan olarak blok stilini kullanır (`display=true`). Satır içi matematiği `$...$` / `\(...\)` içine alın veya `display=false` geçirin.
- `font_size` formülü ölçekler, `color` matematik mürekkep rengini ayarlar; `fill`, `padding` ve hizalama ise kapsayan `Box` öğesini yapılandırır.
- Stilsiz glifler için `font` değerini `"math"` (varsayılan), `"serif"`, `"sans-serif"` veya `"monospace"`, `font_weight` değerini ise `400` (normal) veya `700` (kalın) olarak ayarlayın. `\mathcal{F}` ve `\mathbb{R}` gibi açık LaTeX komutları her zaman kendi özel sembol yazı tiplerini kullanır.

## Parçaları seçme ve düzenleme

- Tam bir alt ifadeyi (`x^2`, `\alpha` veya `\frac{1}{2}` gibi) renklendirmek için `equation.select(part=r"\\alpha", color=Color("blue2"))`, vurguyu temizlemek için ise `equation.select()` çağırın. Kaynak sırasındaki ikinci eşleşmeyi hedeflemek için `occurrence=2` geçirin.
- Tüm ifadeyi değiştirmek için `equation.edit(new_formula)` çağırın veya tek bir parçayı değiştirmek için `part=...` (ve isteğe bağlı olarak `occurrence=...`) ekleyin. Değişmeyen parçalar yeniden akıtılan konumlarına yumuşakça kayar, sınırlayıcılar sürekli olarak yeniden boyutlanır, kaldırılan mürekkep solduktan sonra yeni mürekkep belirir ve etkin herhangi bir seçim otomatik olarak temizlenir.

## Düzenlemeler arasında terimleri eşleştirme

Eski ve yeni formüller arasındaki terimlerin nasıl karşılık geleceğini yönlendirmek için `equation.edit(...)` çağrısına `matches=[{from=..., to=...}]` geçirin. Düz bir dize ilk eşleşmeyi seçer; `{part="x", occurrence=2}` belirli bir eşleşmeyi seçer. Her iki taraftaki eşleşen parçalar görünür, tam ve ayrık olmalıdır:

```ebi-scene
../scenes/tex_matching.ebi
```
