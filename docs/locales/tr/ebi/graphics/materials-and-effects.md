# Malzemeler ve efektler

Bir [`Box`](../layout.md) öğesine `material=...` ile fiziksel veya prosedürel bir doku kazandırın
ya da `effects=[...]` ile görsel katmanlara render sonrası GPU piksel ayarlamaları ekleyin.

## Yüzey malzemeleri

Bir `Box`, yerleşim ve köşe özniteliklerinin yanında bir adet `Material` kabul eder
(pürüzsüz squircle köşeler için `corner_style="continuous"` kullanın):

```ebi-demo-open
fn<sig> sheen(ctx: ShaderContext, sig sweep: Number, shade: Color, shine: Color): Color {
    let light = max(0, 1 - 4 * abs(ctx.u - 0.45 * ctx.v - sweep))
    return Rgb(
        lerp(shade.to_rgb().red, shine.to_rgb().red, light),
        lerp(shade.to_rgb().green, shine.to_rgb().green, light),
        lerp(shade.to_rgb().blue, shine.to_rgb().blue, light),
    )
}

mut progress = 0.12
sig sweep = -0.42 + 1.46 * progress
let glass = Material.glass(blur=4pt, refraction=14pt, tint=Color("yellow1").alpha(24%))
let highlight = sheen(sweep=sweep, shade=Color("dark4"), shine=Color("blue1"))

<Box w-full h-full p-14 gap-10 flex-row items-center fill="dark4">
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Glass</Text>
        <Box w-full h-108 rounded-14 flex-row items-center justify-center fill="dark3" overflow="hidden">
            <Box absolute w-full h-full p-6 gap-5 flex-row>
                <Box flex-1 h-full rounded-3 fill="orange1"/>
                <Box flex-1 h-full rounded-3 fill="blue2"/>
                <Box flex-1 h-full rounded-3 fill="green1"/>
                <Box flex-1 h-full rounded-3 fill="purple2"/>
                <Box flex-1 h-full rounded-3 fill="yellow1"/>
            </Box>
            <Box w-76% h-66% rounded-18 corner_style="continuous" material={glass}/>
        </Box>
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Marble</Text>
        <Box w-full h-108 rounded-18 corner_style="continuous"
            material={Material.marble(color=Color("green1"), vein=Color("green5"), contrast=0.65)}/>
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Shader</Text>
        <Box w-full h-108 rounded-18 corner_style="continuous" material={Material.shader(shader=highlight)}/>
    </Box>
</Box>

animate(progress, to=1, duration=1.8s, ease="linear")
wait(350ms)
```

| Malzeme | Parametreler ve davranış |
| --- | --- |
| `Material.glass(blur?, refraction?, tint?)` | Aynı katmandaki önceki çizimleri kırar ve bulanıklaştırır; arka plan parlaklığına tepki veren aydınlatılmış bir kenar ve pah ekler (`blur` ve `refraction` punto cinsindendir; `tint` alfa değeri ton yoğunluğunu belirler). |
| `Material.paper(color?, grain?, scale?, seed?)` | İnce lifler ve hafif gradyan gürültüsü (`grain` `0..1` aralığında, `scale` `0.01..100` aralığında). Tam sayı `seed` değerleri deterministik olarak tekrarlanır; kesirli `seed` değerleri komşu desenler arasında yumuşak geçiş yapar. |
| `Material.eggshell(color?, grain?, scale?)` | Grenin altında yumuşak ton farklılıkları barındıran pütürlü mat yüzey; `color`, `grain` ve `scale` parametrelerini `paper` ile paylaşır. |
| `Material.marble(color?, vein?, contrast?, scale?)` | Yumuşak damarlı taş (`color` ve `vein` varsayılan olarak `light1` ve `light5`; `contrast` `0..1` aralığında, varsayılan `0.35`; `scale` `0.01..100` aralığında). |
| `Material.hatches(color?, density?, angle?, width?, crosshatch?, length?, roughness?)` | Kutunun `fill` dolgusunun üzerine çizilen üst üste binmiş mürekkep çizgi demetleri (varsayılanlar: 100pt başına `50` çizgi, `0.45pt` genişlik, yaklaşık `45deg`; `roughness` `0..1` aralığında; `crosshatch=false` tek bir ana yönü korur). |
| `Material.shader(shader)` | Kutu yüzeyi boyunca bir [2D piksel shader](shaders.md#2d-pixel-shaders)'ı (`ShaderContext -> Color`) değerlendirir ve bağlı `sig` argümanları değiştikçe canlı olarak güncellenir. |

### Kağıt, yumurta kabuğu ve taramalar

Yüzey kaplamaları, `Box` taşındığında veya döndürüldüğünde kendi `Box` öğesine sabitlenmiş kalır:

```ebi-demo-open
let blue = Color("blue1")
mut seed = 0
sig animated_paper = Material.paper(color=blue, seed=seed)
let ink = Color("dark4").alpha(72%)

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-156 gap-6 flex-col>
        <Text text-sm fill="light1">Animated paper</Text>
        <Box w-full h-134 rounded-6 material={animated_paper}/>
    </Box>
    <Box flex-1 h-156 gap-6 flex-col>
        <Text text-sm fill="light1">Eggshell</Text>
        <Box w-full h-134 rounded-6 material={Material.eggshell(color=blue)}/>
    </Box>
    <Box flex-1 h-156 gap-6 flex-col>
        <Text text-sm fill="light1">Crosshatch</Text>
        <Box w-full h-134 rounded-6 fill="light2" material={Material.hatches(color=ink)}/>
    </Box>
</Box>

animate(seed, to=2, duration=2.4s, ease="linear")
animate(seed, to=0, duration=2.4s, ease="linear")
```

## GPU piksel efektleri

Bir [`Image`](../elements/media.md), [`Video`](../elements/media.md#video), `Material` kullanan `Box`
veya tüm bir [`Scene3D`](../elements/scenes.md#3d-scenes-and-geometry) katmanı üzerinde `effects=[...]`
içinde en fazla sekiz `Effect` değeri verin. Efektler GPU üzerinde liste sırasıyla çalışır ve canlı
sinyalleri kabul eder:

```ebi-demo-open
let base = Material.marble(color=Color("blue1"), vein=Color("blue5"), contrast=0.75)
mut stops = 0

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-148 gap-6 flex-col>
        <Text text-sm fill="light1">Color correction</Text>
        <Box w-full h-126 rounded-10 material={base}
            effects={[Effect.color_correction(exposure=stops, hue=40deg * stops)]}/>
    </Box>
    <Box flex-1 h-148 gap-6 flex-col>
        <Text text-sm fill="light1">Duotone</Text>
        <Box w-full h-126 rounded-10 material={base}
            effects={[Effect.duotone(shadow=Color("dark5"), highlight=Color("orange2"))]}/>
    </Box>
    <Box flex-1 h-148 gap-6 flex-col>
        <Text text-sm fill="light1">Posterize</Text>
        <Box w-full h-126 rounded-10 material={base}
            effects={[Effect.posterize(levels=5)]}/>
    </Box>
</Box>

animate(stops, to=1.1, duration=1.5s, ease="smootherstep")
animate(stops, to=0, duration=1.5s, ease="smootherstep")
```

| Efekt | Parametreler |
| --- | --- |
| `Effect.color_correction(...)` | `exposure` (stop, varsayılan `0`), `gamma` (`1`), `temperature`, `tint`, `brightness`, `contrast`, `hue` (`Angle`, `0deg`), `saturation` (`1`), `value` (`1`). |
| `Effect.invert(amount=1)` | Ters çevrilmiş RGB kanallarına doğru harmanlar (`0..1`). |
| `Effect.posterize(levels=6)` | Renk kanallarını ayrık bantlara nicemler. |
| `Effect.duotone(shadow, highlight)` | Parlaklığı (luminance) iki `Color` uç noktası arasına eşler. |
| `Effect.threshold(threshold=0.5, low, high)` | Pikselleri bir parlaklık eşiğinde `low` ve `high` renklerine ayırır. |
| `Effect.channel_mixer(red, green, blue)` | RGB çıkış kanallarını 3 elemanlı `[r, g, b]` ağırlık listelerinden yeniden eşler. |
