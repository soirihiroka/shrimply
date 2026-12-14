# Kod

```ebi-demo-open
type PreviewEdit = "type" | "morph"
let effect: PreviewEdit = "type"
let pattern = r"0[0-9]"
let replacement = "04"
mut row = 1
mut column = 1
mut cursor_shape: "block" | "bar" = "block"
sig cursors: List<TextCursor> = [TextCursor(row, column, shape=cursor_shape)]
fn highlight(radius: Length): CodeTheme {
    return CodeTheme(selection=Color("#3584e470"), inactive_opacity=0.65, selection_radius=radius)
}

let view = <Code lang="python" width={84%} h-134 font_size={13pt} line_height={18pt}
    theme={highlight(0pt)} cursors={cursors} line_numbers={true} scope_indicators={true}
    position={[0pt, -14pt]} x_align={Align.Center} y_align={Align.Center}>
    def summarize(items):
        total = sum(items)
        return f"{total:02}"

    def report(items):
        label = summarize(items)
        return f"Total: {label}"
</Code>
let command_hint = <Text font={Font(["monospace"])} font_size={14pt} fill="blue2"
    position={[0pt, 81pt]} x_align={Align.Center} y_align={Align.Center}>NORMAL</Text>
view
command_hint
wait(450ms)
command_hint.edit("3Gf0v")
row = 3
column = 21
view.range(regex="0", within=view.range(name="summarize")).select(duration=250ms, ease="smooth")
wait(350ms)
command_hint.edit("l")
column = 22
view.range(regex=pattern).select(duration=250ms, ease="smooth")
view.style(theme=highlight(2pt), duration=500ms, ease="smooth")
wait(400ms)
command_hint.edit("<Esc>")
view.select(duration=200ms)
command_hint.edit(":%s/" + pattern + "/" + replacement + "/")
view.range(regex=pattern).select(duration=250ms, ease="smooth")
wait(650ms)
cursor_shape = "bar"
view.range(regex=pattern).edit(code=replacement, duration=750ms, animation=effect)
wait(400ms)
cursor_shape = "block"
command_hint.edit("ggzc")
row = 1
column = 1
view.range(name="summarize").fold(duration=150ms, ease="smooth")
wait(650ms)
command_hint.edit("zo")
view.range(name="summarize").unfold(duration=150ms, ease="smooth")
wait(900ms)
```

Önizleme, bir Vim düzenleme dizisini izler. `v` karakter bazlı bir seçim başlatır,
`l` seçimi genişletir, `:%s` regex eşleşmesini değiştirir ve `zc` ile `zo`,
`summarize` katlamasını kapatıp açar. Kaynakta `replacement` değerini değiştirin veya `effect = "morph"` seçeneğini deneyin.

Satır içi kaynağa bir `lang` verin ve bunu `code={source}` olarak ya da doğrudan bir XML
gövdesi olarak geçirin. Sahne kaynağına göre göreceli bir dosyayı yüklemek için `src="file.py"` kullanın.
Sabit boyutlar, [kaydırma yapmanıza](elements/box.md#scrolling) veya [uzun satırları sarmanıza](elements/text.md) olanak tanır.

`Code` varsayılan olarak eş aralıklı (monospace) yazı tipini kullanır. `Text` varsayılan olarak sans-serif yazı tipini kullanır.

Her ikisi de bir imleç listesi kabul eder. Satırlar ve sütunlar 1'den başlar. `"bar"` imleci
bir ekleme noktasını işaretler. `"block"` imleci varsayılan olarak sonraki karakteri
kaplar. Her iki şekli de özelleştirmek için `color`, `width` veya `radius` değerlerini ayarlayın.

```ebi
<Text cursors={[
    TextCursor(1, 1, shape="block", color=Color("#62a0ea66")),
    TextCursor(1, 6, width=2pt, radius=1pt),
]}>Ready</Text>
```

## Yama ve düzenleme

`CodeStyle`, `CodeTheme` ve `CodeSpan`, kendi adlarını taşıyan yapıcılar tarafından
döndürülen kayıtları adlandırır. `Text.edit` ve `Code.edit` varsayılan olarak `0s` süresini alır.
Katlama ve açma varsayılan olarak `100ms` sürer. Diğer zamanlanmış yöntemler varsayılan olarak `300ms` sürer.
Zamanlanmış bir düzenlemenin temposunu değiştirmek için `ease` değerini ayarlayın.
Varsayılan değeri `"spring"` şeklindedir.

```ebi-signature
view.edit(text?: String, font?: Font, animation: EditAnimation = "morph"): Animation
code.patch(patch?: String, src?: String, animation: EditAnimation = "morph",
           file?: String, range?: CodeRange): Animation
selection.edit(code?: String, src?: String, animation: EditAnimation = "morph",
               file?: String): Animation
```

Zaman çizelgesi üzerinde bir `Text` veya `Code` içeriğini değiştirmek için `edit(text, font=...)` kullanın.
Mevcut metni koruyup yazı tipini değiştirmek için `edit(font=...)` kullanın. Bir sinyal tarafından yönlendirilen metinlerde, yazı tipini zaman içinde değiştirmek için yazı tipini bir sinyale bağlayın. Bir `Code`, değiştirilen içeriği mevcut dilinde vurgular. Bir kaynak aralığını değiştirmek için `selection.edit(code=...)` kullanın veya `code.patch(patch=...)` yöntemine bir unified diff dizesi geçirin. Her iki yöntem de satır içi içerik yerine `src=...` aracılığıyla bir değiştirme veya yama dosyası kabul eder.
Diff birden fazla dosya için değişiklik içeriyorsa `file` parametresini belirtin.

* `type`, değiştirilen dizinin ortak ön ekini korur, ilk farka kadar geri siler ve ardından yeni metni yazar.
* `morph`, korunan metni taşır ve giren veya çıkan karakterleri soldurur.

`EditAnimation`, `"type" | "morph"` değerlerinden biridir. Zamanlanmış yöntemler `"linear"` veya `"smooth"` gibi bir `Easing` alır.

## Bir aralık seçme

```ebi-signature
code.range(name?: String, level?: Number, line?: Number, end_line?: Number,
           column?: Number, character?: Number, length?: Number,
           regex?: String, occurrence?: Number, within?: CodeRange): CodeRange
code.ranges(name?: String, level?: Number, line?: Number, end_line?: Number,
            column?: Number, character?: Number, length?: Number,
            regex?: String, within?: CodeRange): List<CodeRange>
```

`range` bir seçici ve benzersiz bir eşleşme gerektirir. `ranges` tüm eşleşmeleri döndürür
(boş olabilir); `occurrence` yalnızca `range` üzerinde kullanılabilir.

| Seçici | Anlamı |
| --- | --- |
| `name="WorkQueue.push"` | Nitelikli bildirim adı; benzersiz bir yalın ad da çalışır. |
| `level=2` | Sözdizimi derinliği. |
| `line=24, end_line=28` | Kaynak satır aralığı. |
| `line=24, column=8, length=5` | Bir kaynak satırı içindeki metin. |
| `character=120, length=8` | Genel karakter konumundaki metin. |
| `regex="return [0-9]+", occurrence=2` | Bir regex eşleşmesi; regex süslü parantezleri için ham (raw) dizeler kullanın. |
| `within=code.range(name="WorkQueue")` | Başka bir seçiciyi bu aralıkla sınırlar. |

Satırlar, sütunlar, karakterler ve eşleşme sıraları 1'den başlar. `end_line` seçicisi
ilgili satırı da içerir; döndürülen `CodeRange` bitiş noktaları hariç tutulur (exclusive).
Bağlı aralıklar tek bir görünüme/revizyona aittir. Bir yamadan sonra yeniden sorgulayın; satır içi
zincirler, animasyonları yerleştirildiğinde çözümlenir.

## Katlama ve biçimlendirme

```ebi-demo-open
let alternate: "fade" | "morph" = "fade"
let view = <Code lang="python" width={86%} h-114 font_size={12pt}
    line_numbers={true} scope_indicators={true}
    x_align={Align.Center} y_align={Align.Center}>
    def total(x, y):
        result = x + y
        return result

    print(total(2, 3))
</Code>
let scope = view.range(name="total")
view
wait(500ms)
scope.fold(duration=300ms, ease="linear")
wait(400ms)
scope.unfold(duration=300ms, ease="linear")
wait(500ms)
scope.fold(animation=alternate, duration=300ms, ease="linear")
wait(400ms)
scope.unfold(animation=alternate, duration=300ms, ease="linear")
wait(500ms)
```

İlk katlama ve açma varsayılan olarak `"collapse"` ve `"expand"` kullanır. Aşağıdaki satırlar hareket ettikçe gövdenin görünür yüksekliği değişir. İkinci çift, düzenler arasında çapraz geçiş yapmak için `"fade"` kullanır. Korunan metni taşımak ve değişen parçaları soldurmak için `alternate = "morph"` seçeneğini deneyin.

```ebi-signature
selection.fold(animation: "collapse" | "morph" | "fade" = "collapse"): Animation
selection.unfold(animation: "expand" | "morph" | "fade" = "expand"): Animation
selection.select(): Animation
selection.scroll_to(align: "nearest" | "start" | "center" | "end" = "nearest"): Animation
selection.style(style: CodeStyle): Animation
code.select(ranges?: List<CodeRange>): Animation
code.style(spans?: List<CodeSpan>, theme?: CodeTheme,
           line_numbers?: Bool, scope_indicators?: Bool): Animation
```

Katlamalar her kapsamı bağımsız olarak etkiler. Bir satır veya regex seçimi, onu çevreleyen en içteki kapsamı seçer. Aynı animasyon seçenekleri `code.fold(range=selection)` ve `code.unfold(range=selection)` ile de çalışır.

`CodeStyle` dolgu, arka plan, opaklık, kalın, italik, altı çizili ve üstü çizili özelliklerini kabul eder; `CodeTheme` adlandırılmış yakalama kurallarını uygular ve `CodeSpan` belirtilen kaynak aralıklarını geçersiz kılar. Sonraki aralıklar önceliklidir. `code.select()` seçimi temizler; `code.style(spans=[])` aralık geçersiz kılmalarını temizler.

Vurgu rengini ve alfa değerini kontrol etmek için `CodeTheme` üzerinde `selection` değerini, köşe yarıçapını kontrol etmek için `selection_radius` değerini ayarlayın. Bir aralık seçiliyken her iki değişikliği de canlandırmak için `code.style(theme=..., duration=...)` kullanın. Çevredeki kodu tam opaklıkta tutmak için `inactive_opacity=1` ayarlayın.

Satır numaraları ve kapsam göstergeleri varsayılan olarak gizlidir. Bunları `code.style(line_numbers=true, scope_indicators=true)` ile canlandırın. Kapsam okları katlamayla birlikte döner. Bir sinyale ait özellik, ikinci bir stil/yama yazıcısı yerine kendi girdisi aracılığıyla değiştirilmelidir.

Dahili diller: Ebi, Python, Rust, JavaScript, TypeScript, TSX, C/C++, JSON, Bash, TOML, YAML, SQL ve düz metin. Görüntülenen geçersiz kod, sözdizimi tanılamalarıyla birlikte görünür kalır.
