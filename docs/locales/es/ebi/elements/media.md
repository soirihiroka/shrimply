# Imagen y vídeo

Usa `<Image>` para mostrar mapas de bits, archivos SVG, [texturas](../graphics/textures.md) procedimentales o [shaders de píxeles 2D](../graphics/shaders.md#2d-pixel-shaders), `<Video>` para superponer clips de vídeo dentro de una escena y `<QrCode>` para renderizar códigos QR escaneables conforme a ISO/IEC 18004. Los tres admiten recorte redondeado, modos `fit` y [efectos `Effect` de píxeles en GPU](../graphics/materials-and-effects.md#gpu-pixel-effects) por capa.

```ebi-demo-open
let flowers = "https://cdn.jsdelivr.net/gh/mdn/shared-assets@bce59dcddb61940e27bb690b1298b1b311a4a7cf/videos/flower.mp4"
let insect = "https://upload.wikimedia.org/wikipedia/commons/0/04/Bumblebee_on_flowers.webm"
let speed: Number<0.25, 3, 0.05> = reflect(1, label="Playback speed")
mut intro = 0.0
mut split = 0.0
mut expand = 0.0
mut outro = 0.0

fn monochrome(amount: Number, red: Number, green: Number, blue: Number): List<Effect> {
    let luma = [0.2126, 0.7152, 0.0722] * amount
    let color = 1.0 - amount
    return amount == 0.0 ? [] : [Effect.channel_mixer(red=[color, 0, 0] + red * luma,
        green=[0, color, 0] + green * luma, blue=[0, 0, color] + blue * luma)]
}

let left = <Video src={flowers} width={100% - 52% * split} height={100% - 18% * split}
    position={[-25% * split, 0%]} radius={18pt * split} opacity={intro * (1.0 - expand)}
    effects={monochrome(split, 0.98, 0.67, 0.36)} fit="cover" offset={500ms} rate={speed} loop={true}/>
let right = <Video src={insect} width={48% + 52% * expand} height={82% + 18% * expand}
    position={[(76% - 51% * split) * (1.0 - expand), 0%]} radius={18pt * (1.0 - expand)} opacity={1.0 - outro}
    effects={monochrome(1.0 - expand, 0.35, 0.85, 0.98)} fit="cover" rate={speed} loop={true}/>

left
animate(intro, to=1.0, duration=650ms, ease="smootherstep")
wait(450ms)
right
animate(split, to=1.0, duration=1.2s, ease="spring")
wait(900ms)
animate(expand, to=1.0, duration=1.3s, ease="spring")
wait(700ms)
animate(outro, to=1.0, duration=650ms, ease="smootherstep")
wait(300ms)
```

[Clip de flor de MDN](https://github.com/mdn/shared-assets/tree/main/videos) y [clip de abejorro por Роман Рябенко, CC0](https://commons.wikimedia.org/wiki/File:Bumblebee_on_flowers.webm).

## Imagen

Pasa una `Texture`, `ShaderTexture(...)`, una ruta relativa al archivo `.ebi` o una URL HTTPS a `src`. `<Image>` acepta todos los [formatos de mapa de bits decodificados por `Texture`](../graphics/textures.md#creating-and-loading-textures), además de archivos y URLs SVG.

- Establece `width` o `height` para conservar la relación de aspecto, o establece ambos con `fit="cover"` para un recorte centrado.
- El redondeo de esquinas (`radius`, `rounded-lg`, `rounded-full`) recorta por igual texturas, mapas de bits y archivos SVG.

```ebi
<Image src={texture} width={60%} rounded-lg border-1 border-light4 opacity={0.9}/>
```

### Animar parte de un SVG

Apunta al `id` de un elemento o grupo SVG dibujable (sin `#`) usando `part="needle"` para renderizar solo ese subárbol y `exclude="needle"` para renderizar todo lo demás. Ambas capas conservan el viewBox del SVG, las transformaciones ancestrales, las máscaras y los recortes, y rotan alrededor del centro del marco de la imagen (como en este [SVG de dial](../../img/ebi-dial.svg)):

```ebi-demo-open
let dial = "https://raw.githubusercontent.com/soirihiroka/shrimply/main/docs/source/img/ebi-dial.svg"
let hand = <Image src={dial} part="needle" width={180pt} rotation={-125deg}
    x_align={Align.Center} y_align={Align.Center}/>
<Image src={dial} exclude="needle" width={180pt} x_align={Align.Center} y_align={Align.Center}/>
hand.rotate_to(95deg, duration=1.6s, ease="smootherstep")
hand.rotate_to(35deg, duration=900ms)
wait(400ms)
hand.rotate_to(-125deg, duration=900ms, ease="smootherstep")
```

Cada `<Image>` selecciona como máximo un `id` único en el árbol principal de dibujo (los ID dentro de `<defs>` o los ID ausentes o duplicados fallan en el momento de preparación).

## Vídeo

Una capa `<Video>` comienza a reproducirse cuando se monta en la línea de tiempo:

- `offset` elige la marca de tiempo inicial en el medio de origen.
- `rate` escala la velocidad de reproducción (`1` es velocidad normal, `0.5` es media velocidad).
- `loop=true` repite de forma continua; cuando es `false`, se mantiene el último fotograma.
- `<Video>` renderiza únicamente fotogramas visuales; coloca el audio de la banda sonora en una pista de audio en Shrimply.
- Los clips remotos en el navegador requieren una URL HTTPS navegable (seekable) con CORS habilitado y `Content-Range` expuesto.

```ebi
<Video src="clips/water.mp4" width={60%} height={50%} fit="cover" rounded-lg
    effects={[Effect.color_correction(exposure=0.3, saturation=0.8)]}/>
wait(4s)
```

**Inochi2D**

Coloca un archivo `.inp` o `.inx` local junto al archivo Ebi. Usa los nombres exactos de los parámetros y nodos de física de tu rig. El siguiente ejemplo gira la cabeza, libera todos los controladores de física y luego los reinicia.

```ebi
let avatar = <Inochi2D src="Aka.inx" width={480pt} height={480pt}
    keys={[
        {at: 0s, name: "Head:: Yaw-Pitch", x: -0.7, y: 0},
        {at: 1s, name: "Head:: Yaw-Pitch", x: 0.7, y: 0}
    ]}
    switches={[
        {at: 800ms, node: "*", enabled: false},
        {at: 1500ms, node: "*", enabled: true}
    ]} />
Animation(children=[avatar])
wait(2s)
```

Los tiempos siguen el reloj de reproducción del elemento. Los valores usan los rangos de parámetros del rig. Pon `y` en cero para un parámetro unidimensional. Cada pista interpola linealmente desde su valor predeterminado y mantiene su último fotograma clave. La física comienza habilitada a menos que establezcas `physics={false}`. Sustituye `*` por el nombre de un controlador para controlar solo ese controlador. Prevalece el último cambio aplicable. Mientras está deshabilitado, un controlador deja su parámetro de destino disponible para animación directa.

El motor de renderizado admite texturas PNG y TGA, partes, compuestos, grupos de malla y física de péndulo simple. Vuelve a dibujar la malla deformada al tamaño de salida. Las animaciones incrustadas en el modelo y las texturas BC7 no son compatibles.

## Código QR

Usa `<QrCode>` para colocar un código QR nítido y escaneable conforme a ISO/IEC 18004 directamente en una escena, o [`Texture.qr_code`](../graphics/textures.md#creating-and-loading-textures) para generarlo como `Texture` para composición, filtros o materiales 3D.

```ebi-demo-open
mut hue = 220deg
sig accent = Oklch(0.32, 0.14, hue)
let qr = <QrCode data="https://shrimply.dev" ec="H" dark={accent} light="light1"
    width={148pt} rounded-lg x_align={Align.Center} y_align={Align.Center}/>

qr
animate(hue, to=340deg, duration=1.8s, ease="smootherstep")
animate(hue, to=220deg, duration=1.8s, ease="smootherstep")
```

```ebi-signature
QrCode(
    data: String,
    ec: "L" | "M" | "Q" | "H" = "M",
    quiet_zone: Number = 4,
    dark: Color = Color("#000000"),
    light: Color = Color("#ffffff"),
    module_size: Number = 1,
    version?: Number,
    mask?: Number,
    boost_ec: Bool = false,
    fit: "contain" | "fill" | "cover" = "contain"
): Element
```

| `ec` | Capacidad de recuperación | Uso habitual |
| --- | --- | --- |
| `"L"` | ~7% | Símbolo más compacto cuando el contraste de impresión o pantalla es limpio. |
| `"M"` | ~15% (predeterminado) | Equilibrio general entre densidad y resistencia. |
| `"Q"` | ~25% | Mayor tolerancia al ruido o a tamaños de pantalla pequeños. |
| `"H"` | ~30% | Redundancia máxima, útil al superponer una insignia o logotipo central. |

- `quiet_zone` establece el ancho del borde claro en módulos (`4` por defecto, `0` sin borde).
- `dark` y `light` aceptan cualquier `Color` (o la forma abreviada de cadena de color, como `dark="blue5"` y `light="transparent"` en etiquetas XML).
- `module_size` establece el tamaño en píxeles de cada módulo cuadrado (`1` por defecto, que escala con nitidez mediante muestreo por vecino más cercano).
- Omite `version` (`1..40`) y `mask` (`0..7`) para elegir automáticamente el tamaño mínimo y la máscara óptima; pasa `boost_ec=true` (o simplemente `boost_ec` en etiquetas) para subir automáticamente la corrección de errores cuando siga cabiendo en la versión elegida.
- `fit` toma `"contain"` de forma predeterminada para que los módulos sigan siendo cuadrados dentro de límites no cuadrados.
- Todas las opciones QR aceptan señales reactivas y comparten la caché de `Texture.qr_code`.
