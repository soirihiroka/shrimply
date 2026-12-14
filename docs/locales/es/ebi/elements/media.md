# Imagen y vídeo

Usa `<Image>` para mostrar mapas de bits, archivos SVG o
[texturas](../types/textures.md) procedimentales, y `<Video>` para superponer clips de vídeo en una
escena. Ambos admiten recorte redondeado, modos `fit` y efectos `Effect` de GPU por capa.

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

Pasa una `Texture`, una ruta de imagen local o una URL HTTPS a `src`. `<Image>`
admite todos los [formatos de mapa de bits decodificados por `Texture`](../types/textures.md#creating-and-loading-textures),
así como rutas y URL de SVG.

- Establece una dimensión (`width` o `height`) para conservar la relación de aspecto, o establece ambas
  con `fit="cover"` para un recorte centrado.
- El redondeado (`radius`, `rounded-lg`, `rounded-full`) recorta la propia imagen,
  incluidas las texturas y los SVG.

```ebi
<Image src={texture} width={60%} rounded-lg border-1 border-light4 opacity={0.9}/>
```

Para procesar píxeles directamente antes de mostrarlos, carga o crea una
[Texture](../types/textures.md), o renderiza texturas procedimentales con una
[función de GPU](../functions.md#gpu-functions).

## Vídeo

Un clip de `<Video>` comienza a reproducirse cuando aparece su capa.

- `offset` selecciona la marca de tiempo inicial en el origen.
- `rate` escala la velocidad de reproducción (`1` es velocidad normal, `0.5` es mitad de velocidad).
- `loop=true` repite el clip; con la repetición desactivada, el último fotograma se mantiene durante el
  resto de la capa.
- `Video` renderiza únicamente fotogramas de vídeo: añade el audio por separado en Shrimply.
- Usa una ruta relativa al archivo `.ebi` para clips locales. Los clips remotos en el
  navegador requieren una URL HTTPS que admita desplazamiento temporal (seekable) con CORS habilitado y `Content-Range`
  expuesto.

```ebi
<Video src="clips/water.mp4" width={60%} height={50%} fit="cover" rounded-lg
    effects={[Effect.color_correction(exposure=0.3, saturation=0.8)]}/>
wait(4s)
```

## Efectos de GPU

`effects` ejecuta una lista de efectos de píxeles en GPU en orden después de renderizar una `Image`,
`Video` o un `Box` respaldado por `Material`. Aplica los efectos de píxeles a toda una
capa [`Scene3D`](scene-3d.md) para conservar el orden de profundidad.

```ebi
mut exposure = 0
<Image src={texture} width={60%}
    effects={[Effect.color_correction(exposure=exposure, saturation=0.8), Effect.posterize(levels=12)]}/>
animate(exposure, to=1, duration=1.4s, ease="smootherstep")
```

Entre los efectos disponibles se incluyen `Effect.color_correction` (`exposure` en pasos de exposición, `hue`
como ángulo, y `gamma`/`saturation`/`value` con valor predeterminado `1`), `invert`,
`posterize`, `duotone`, `threshold` y `channel_mixer`.
