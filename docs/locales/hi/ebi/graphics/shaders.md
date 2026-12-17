# शेडर्स

टाइप्ड Ebi फ़ंक्शन लिखें जो 2D टेक्सचर, बॉक्स मटेरियल और प्रोग्रामेबल 3D मेश के लिए
WebGPU शेडर्स में कंपाइल होते हैं, और नाम से कॉन्स्टेंट्स व लाइव `sig` यूनिफ़ॉर्म्स को बाइंड
करने के लिए [पार्शियल एप्लिकेशन](../functions.md#partial-application) का उपयोग करें।

## 2D पिक्सेल शेडर्स

कोई भी शुद्ध (pure) या `<sig>` Ebi फ़ंक्शन जो `ctx: ShaderContext` लेता है और
`Color` लौटाता है, `ShaderTexture(shader=...)` या
[`Material.shader(shader=...)`](materials-and-effects.md#surface-materials) को चला सकता है:

```ebi-demo-open
fn<sig> rings(ctx: ShaderContext, sig phase: Number, shadow: Color, tint: Color): Color {
    let x = ctx.aspect * (2 * ctx.u - 1) - 0.26 * cos(phase)
    let y = 2 * ctx.v - 1 - 0.26 * sin(phase)
    let distance = hypot(x, y)
    let wave = 0.5 + 0.5 * cos(20 * distance - 3 * phase)
    let glow = wave * wave / (1 + 1.15 * distance * distance)
    return Rgb(
        lerp(shadow.to_rgb().red, tint.to_rgb().red, glow),
        lerp(shadow.to_rgb().green, tint.to_rgb().green, glow),
        lerp(shadow.to_rgb().blue, tint.to_rgb().blue, glow),
    )
}

fn<sig> plasma(ctx: ShaderContext, sig phase: Number): Color {
    let x = ctx.aspect * (2 * ctx.u - 1)
    let y = 2 * ctx.v - 1
    let flow_x = x + 0.38 * sin(2 * y + 0.95 * cos(3 * x + phase))
    let flow_y = y + 0.33 * cos(2.4 * x - 0.95 * sin(3 * y - phase))
    let current = sin(3.8 * flow_x + 2.6 * flow_y + 1.4 * sin(2.7 * flow_y - phase))
    let shear = cos(1.7 * flow_x - 4.6 * flow_y + 1.2 * sin(2.1 * flow_x + phase))
    let seam = sin(4.5 * flow_y + 2.4 * flow_x + 1.6 * current)
    let glow = 0.5 + 0.24 * current + 0.18 * shear + 0.08 * seam
    let rim = 1 - abs(seam)
    let hue = TAU * (0.56 + 0.89 * glow - 0.21 * shear)
    let highlight = glow * glow * (0.6 * glow + 0.18 * rim * rim)
    let chroma = 0.5 * glow * (1 - highlight)
    return Rgb(
        highlight + chroma * (1 + cos(hue)),
        highlight + chroma * (1 + cos(hue - TAU / 3)),
        highlight + chroma * (1 + cos(hue + TAU / 3)),
    )
}

mut progress = 0
sig phase = TAU * progress
let ripple_shader = rings(phase=phase, shadow=Color("dark4"), tint=Color("blue1"))
let plasma_shader = plasma(phase=phase)

<Box w-full h-full p-14 gap-10 flex-row fill="#11141D">
    <Box flex-1 h-full p-8 rounded-lg fill="#202638">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader=ripple_shader)}/>
    </Box>
    <Box flex-1 h-full p-8 rounded-lg fill="#302331">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader=plasma_shader)}/>
    </Box>
</Box>
animate(progress, to=1, duration=6s, ease="linear")
```

### `ShaderContext` और शेडर सबसेट

- `ctx.u`, `ctx.v`, और `ctx.uv` ऊपरी-बाएँ कोने से `0..1` में नॉर्मलाइज़्ड निर्देशांक हैं;
  `ctx.resolution` पिक्सेल में `[width, height]` है; `ctx.aspect` `width / height` है;
  `ctx.dpi` व्यूपोर्ट का DPI है।
- प्रदर्शित करने वाले [`Image`](../elements/media.md) के पिक्सेल आकार से अपने-आप मेल
  खाने के लिए `ShaderTexture(shader=...)` पर `size` छोड़ दें, या निश्चित आकार का
  [`Texture`](textures.md) बेक करने के लिए `size=[w, h]` पास करें।
- यूनिट-रहित `Number`, `Bool`, `Color`, और निश्चित आकार की संख्यात्मक `List`।
  बाउंड `sig` आर्ग्यूमेंट्स हर फ़्रेम पर पुनः सैंपल होते हैं।
- अंकगणित, तुलनाएँ, `let`, `if`, `return`, कॉन्स्टेंट लिस्ट इंडेक्सिंग, `Rgb`,
  लिटरल `Color`, `.to_rgb()` चैनल रीड्स, साझा गणित फ़ंक्शन और शुद्ध हेल्पर फ़ंक्शन
  के कॉल (GPU पर 32-बिट फ़्लोट में मूल्यांकित)।
- `shader_wgsl(shader=ripple_shader)` बिना GPU पास चलाए कंपाइल किए गए
  WGSL कंप्यूट शेडर का सोर्स स्ट्रिंग लौटाता है।

## साझा CPU और GPU गणित और नॉइज़

सामान्य Ebi एक्सप्रेशन और GPU शेडर्स स्केलर ऑपरेशन (`fract`, `lerp`, `smoothstep`,
`clamp`, त्रिकोणमिति), 2–4 तत्वों वाली संख्यात्मक सूचियों पर वेक्टर ऑपरेशन (`dot`,
`norm`, `normalize`, और 3-तत्व `cross`, जहाँ शून्य वेक्टर को नॉर्मलाइज़ करने पर शून्य
मिलता है), और एनालिटिक डेरिवेटिव्स के साथ 2D ग्रेडिएंट नॉइज़ साझा करते हैं:

| फ़ंक्शन | रिटर्न | लैटिस और इंटरपोलेशन |
| --- | --- | --- |
| `perlin_noise([x, y])` | `[value, dx, dy]` | वर्गाकार लैटिस पर क्विंटिक इंटरपोलेशन के साथ बेहतर Perlin नॉइज़। |
| `simplex_noise([x, y])` | `[value, dx, dy]` | त्रिभुजाकार लैटिस पर रेडियल फ़ॉलऑफ़ के साथ Simplex ग्रेडिएंट नॉइज़। |

## 3D मेश शेडर्स

[`Mesh3D`](../elements/scenes.md#3d-scenes-and-geometry) चार वैकल्पिक GPU चरणों का समर्थन
करता है—मौजूदा मेश को डिस्प्लेस और शेड करने के लिए या GPU पर प्रोसीजरल रूप से वर्टेक्स और
त्रिभुज बनाने के लिए। जब फ़्रैगमेंट आउटपुट हमेशा पूरी तरह अपारदर्शी हो, तो ट्रांसपेरेंसी पास
छोड़ने के लिए `opaque=true` सेट करें।

| `Mesh3D` पैरामीटर | कॉन्टेक्स्ट पैरामीटर | रिटर्न प्रकार | उद्देश्य |
| --- | --- | --- | --- |
| `vertex` | `ctx: VertexContext` (`{position: List<Length, 3>, normal: List<Number, 3>}`) | `List<Length, 3>` या `{position: List<Length, 3>, varying: V}` | ऑब्जेक्ट-स्पेस वर्टेक्स को विस्थापित करें और वैकल्पिक रूप से अधिकतम 8 इंटरपोलेटेड `varying` घटक उत्सर्जित करें। |
| `fragment` | `ctx: FragmentContext` (`{position, normal, front_facing: Bool, pixel_size: Length}`), साथ में वैकल्पिक `varying: V` | `Color` | प्रत्येक फ़्रैगमेंट को शेड करें; अधिकतम 4 [`Texture`](textures.md) आर्ग्यूमेंट्स बाइंड कर सकता है और `tex.sample(uv, repeat_x=...)` कॉल कर सकता है। |
| `generate_vertex` (`vertex_count` के साथ) | `ctx: MeshIndex` (`{index, vertex_count, triangle_count}`) | `MeshVertex` (`{position: List<Length, 3>, normal: List<Number, 3>}`) | CPU वर्टेक्स सूचियाँ अपलोड किए बिना GPU पर प्रोसीजरल रूप से मेश वर्टेक्स बनाएँ। |
| `generate_triangle` (`triangle_count` के साथ) | `ctx: MeshIndex` (`{index, vertex_count, triangle_count}`) | `List<Number, 3>` | GPU पर शून्य-आधारित `[i0, i1, i2]` वर्टेक्स इंडेक्स ट्रिपल्स उत्सर्जित करें। |

### वर्टेक्स और फ़्रैगमेंट विरूपण

```ebi-scene
../scenes/mesh_ball.ebi
```

### प्रोसीजरल GPU मेश जनरेशन (महासागर)

`generate_vertex` और `generate_triangle` के साथ GPU पर जनरेट किया गया प्रोसीजरल महासागर मेश:

```ebi-scene
../scenes/mesh_shaders.ebi
```

[सीन सोर्स](../scenes/mesh_shaders.ebi) ·
[Kloppenheim 06 (Pure Sky) HDRI, CC0](https://polyhaven.com/a/kloppenheim_06_puresky) ·
[Crest](https://github.com/ivdstudios/crest-oceanrender) ·
[Blender नॉइज़ ऑक्टेव्स](https://docs.blender.org/manual/en/5.3/render/shader_nodes/textures/noise.html)
