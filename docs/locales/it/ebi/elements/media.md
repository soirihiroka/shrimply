# Immagini e video

Usa `<Image>` per mostrare bitmap, SVG, [texture](../graphics/textures.md) procedurali o [shader di pixel 2D](../graphics/shaders.md#2d-pixel-shaders), `<Video>` per sovrapporre clip video all'interno di una scena e `<QrCode>` per renderizzare codici QR scansionabili ISO/IEC 18004. Tutti e tre supportano il ritaglio arrotondato, le modalità `fit` e gli [`Effect` di pixel GPU](../graphics/materials-and-effects.md#gpu-pixel-effects) per livello.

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

[Clip del fiore da MDN](https://github.com/mdn/shared-assets/tree/main/videos) e [clip del bombo di Роман Рябенко, CC0](https://commons.wikimedia.org/wiki/File:Bumblebee_on_flowers.webm).

## Immagine

Passa a `src` una `Texture`, `ShaderTexture(...)`, un percorso relativo al file `.ebi` oppure un URL HTTPS. `<Image>` accetta tutti i [formati bitmap decodificati da `Texture`](../graphics/textures.md#creating-and-loading-textures) oltre a file e URL SVG.

- Imposta `width` oppure `height` per preservare le proporzioni, o imposta entrambi con `fit="cover"` per un ritaglio centrato.
- L'arrotondamento degli angoli (`radius`, `rounded-lg`, `rounded-full`) ritaglia allo stesso modo texture, bitmap e SVG.

```ebi
<Image src={texture} width={60%} rounded-lg border-1 border-light4 opacity={0.9}/>
```

### Animare parte di un SVG

Seleziona l'`id` di un elemento o gruppo SVG disegnabile (senza `#`) usando `part="needle"` per renderizzare solo quel sottoalbero ed `exclude="needle"` per renderizzare tutto il resto. Entrambi i livelli preservano la viewBox dell'SVG, le trasformazioni degli antenati, le maschere e i ritagli, e ruotano attorno al centro della cornice dell'immagine (come in questo [SVG di quadrante](../../img/ebi-dial.svg)):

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

Ogni `<Image>` seleziona al massimo un `id` univoco nell'albero di disegno principale (gli ID dentro `<defs>` o gli ID mancanti/duplicati generano un errore in fase di preparazione).

## Video

Un livello `<Video>` avvia la riproduzione quando viene montato sulla timeline:

- `offset` sceglie il timestamp iniziale nel file multimediale sorgente.
- `rate` scala la velocità di riproduzione (`1` è la velocità normale, `0.5` è metà velocità).
- `loop=true` ripete continuamente; quando è `false`, l'ultimo fotogramma rimane fermo.
- `<Video>` renderizza solo fotogrammi visivi; posiziona la colonna sonora su una traccia audio in Shrimply.
- Le clip remote nel browser richiedono un URL HTTPS ricercabile (seekable) con CORS abilitato e `Content-Range` esposto.

```ebi
<Video src="clips/water.mp4" width={60%} height={50%} fit="cover" rounded-lg
    effects={[Effect.color_correction(exposure=0.3, saturation=0.8)]}/>
wait(4s)
```

**Inochi2D**

Posiziona un file `.inp` o `.inx` locale accanto al file Ebi. Usa i nomi esatti dei parametri e dei nodi fisici del tuo rig. L'esempio seguente ruota la testa, rilascia tutti i driver fisici, quindi li riavvia.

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

I tempi seguono il clock di riproduzione dell'elemento. I valori usano gli intervalli dei parametri del rig. Imposta `y` su zero per un parametro monodimensionale. Ogni traccia interpola linearmente dal suo valore predefinito e mantiene l'ultimo fotogramma chiave. La fisica parte abilitata a meno che non imposti `physics={false}`. Sostituisci `*` con il nome di un driver per controllare solo quel driver. Vince l'ultimo selettore applicabile. Mentre è disabilitato, un driver lascia il suo parametro di destinazione disponibile per l'animazione diretta.

Il motore di rendering supporta texture PNG e TGA, parti, compositi, gruppi di mesh e fisica a pendolo semplice. Ridisegna la mesh deformata alle dimensioni di output. Le animazioni integrate nel modello e le texture BC7 non sono supportate.

## Codice QR

Usa `<QrCode>` per inserire un codice QR ISO/IEC 18004 nitido e scansionabile direttamente in una scena, oppure [`Texture.qr_code`](../graphics/textures.md#creating-and-loading-textures) per generarne uno come `Texture` per compositing, filtri o materiali 3D.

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

| `ec` | Capacità di recupero | Uso tipico |
| --- | --- | --- |
| `"L"` | ~7% | Simbolo più compatto quando il contrasto di stampa o schermo è pulito. |
| `"M"` | ~15% (predefinito) | Equilibrio generico tra densità e resilienza. |
| `"Q"` | ~25% | Maggiore tolleranza al rumore o a schermi piccoli. |
| `"H"` | ~30% | Ridondanza massima, utile quando si sovrappone un badge o un logo al centro. |

- `quiet_zone` imposta la larghezza del bordo chiaro in moduli (predefinito `4`, `0` senza bordo).
- `dark` e `light` accettano qualsiasi `Color` (o una stringa di colore abbreviata come `dark="blue5"` e `light="transparent"` nei tag XML).
- `module_size` imposta la dimensione in pixel di ciascun modulo quadrato (predefinito `1`, che scala in modo nitido con campionamento nearest-neighbor).
- Ometti `version` (`1..40`) e `mask` (`0..7`) per il dimensionamento minimo automatico e la selezione ottimale della maschera; passa `boost_ec=true` (o il solo `boost_ec` nei tag) per aumentare automaticamente la correzione degli errori quando rientra comunque nella versione scelta.
- `fit` ha come valore predefinito `"contain"`, in modo che i moduli restino quadrati dentro limiti non quadrati.
- Tutte le opzioni QR accettano segnali reattivi e condividono la cache di `Texture.qr_code`.
