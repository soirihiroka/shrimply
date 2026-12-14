# Grafikler

Bir grafik için `Axes()`, bir ızgara için `NumberPlane()` ile başlayın. Eğriler,
işaretçiler, kılavuzlar ve etiketler aynı koordinatlarla yerleştirilir. Bu görseller,
yerleştirebileceğiniz ve canlandırabileceğiniz Ebi öğeleridir.

```ebi-demo-open
let ax = NumberPlane(x_range=[-6, 6, 2], y_range=[-2, 2, 1])
let amplitude = reflect(1)
fn wave(x: Number, phase: Number): Number {
    return amplitude * sin(x + phase)
}
mut phase = 0
<Plot axes={ax}>
    {ax.plot(wave, parameter=phase, fill=Color("blue2"))}
    {ax.scatter([[0, wave(0, phase)]], radius=4pt, fill=Color("orange3"))}
</Plot>
animate(phase, to=TAU, duration=3s, ease="linear")
```

Eğri ve işaretçinin birlikte hareket ettiğini görmek için **Amplitude** değerini
değiştirin. Koordinatlarını aynı sinyalden alırlar. `Plot` öğesini taşımak,
eksenlerini ve tüm alt öğelerini birlikte taşır. Her seri bağımsız bir öğe
olarak da bağlanabilir ve canlandırılabilir. Ayrı bir `x_range` vermediğiniz
sürece çizim, x ekseni aralığını kullanır. Eksenler için üçüncü aralık değeri
ölçek çizgisi adımıdır. Bir çizimin örnekleme aralığında ise örnekleme adımını
denetler. `320pt` gibi Ebi uzunlukları `x_length` ve `y_length` değerlerini ayarlar.

## Grafik kılavuzları

- <span id="plot-functions-data-and-annotations"></span>[İşlevler ve veriler](charts/functions-and-data.md) eksenleri, eğrileri, noktaları ve açıklamaları kapsar.
- <span id="show-a-distribution"></span><span id="choose-a-plot"></span>[Dağılımlar](charts/distributions.md) histogramları, yoğunluk tahminlerini ve istatistiksel grafikleri kapsar.
- <span id="transition-from-a-flat-plot-to-3d"></span><span id="add-a-3d-surface"></span>[3B grafikler](charts/3d-plots.md) 3B yörüngeleri, yüzeyleri, akış alanlarını ve vektör alanlarını kapsar.
