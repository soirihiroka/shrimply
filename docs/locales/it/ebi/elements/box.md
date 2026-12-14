# Box e layout

```ebi-demo-open
fn tiles(): List<Element> {
    return [
        <Box w-26 h-full shrink-0 rounded-5 bg-blue3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-purple3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-orange3/>,
        <Box w-26 h-full shrink-0 rounded-5 bg-green3/>,
    ]
}

let row_count = 4
let label_height = 15pt
let section_gap = 5pt

fn caption(label: String): Element {
    return <Text text-sm height={label_height} fill="light1">{label}</Text>
}

mut compression = 0
sig row_width = 100% - 42% * compression
sig row_height = 32pt - 6pt * compression
sig column_width = 100% - 18% * compression
sig column_height = row_count * row_height + (row_count - 1) * (label_height + 2 * section_gap)

<Box w-94% h-244 p-10 gap-12 flex-row items-start rounded-xl bg-dark4
    x_align={Align.Center} y_align={Align.Center}>
    <Box w-70% shrink-0 flex-col gap={section_gap}>
        {caption("Fixed gap")}
        <Box width={row_width} height={row_height} p-6 flex-row gap-10 items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Space between")}
        <Box width={row_width} height={row_height} p-6 flex-row justify-between items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Space around")}
        <Box width={row_width} height={row_height} p-6 flex-row justify-around items-center
            rounded-8 bg-dark3 children={tiles()}/>
        {caption("Row growth")}
        <Box width={row_width} height={row_height} p-6 gap-10 flex-row rounded-8 bg-dark3>
            <Box w-26 h-full shrink-0 rounded-5 bg-blue3/>
            <Box basis-48 grow h-full rounded-5 bg-purple3/>
            <Box basis-52 flex_grow={2} h-full rounded-5 bg-orange3/>
            <Box w-26 h-full shrink-0 rounded-5 bg-green3/>
        </Box>
    </Box>
    <Box grow flex-col gap={section_gap}>
        {caption("Column growth")}
        <Box width={column_width} height={column_height} p-6 gap-6 flex-col items-center rounded-8 bg-dark3>
            <Box w-26 h-18 shrink-0 rounded-5 bg-blue3/>
            <Box w-26 basis-60 grow rounded-5 bg-purple3/>
            <Box w-26 basis-60 flex_grow={2} rounded-5 bg-orange3/>
            <Box w-26 h-18 shrink-0 rounded-5 bg-green3/>
        </Box>
    </Box>
</Box>

wait(450ms)
animate(compression, to=1, duration=1100ms, ease="smootherstep")
wait(450ms)
animate(compression, to=0, duration=1100ms, ease="smootherstep")
```

Man mano che i riquadri cambiano dimensione, `gap-10` mantiene i riquadri della prima riga distanziati di 10 punti.
`justify-between` distribuisce lo spazio disponibile tra i riquadri. Con
`justify-around`, gli spazi esterni sono larghi la metà degli spazi tra i riquadri.

Negli esempi di crescita, i riquadri blu e verde mantengono la loro dimensione lungo l'asse principale con
`shrink-0`. I riquadri viola e arancione partono dalle rispettive dimensioni `basis-*` e
si restringono quando lo spazio scarseggia. Quando c'è spazio per crescere, l'arancione occupa il doppio dello
spazio extra rispetto al viola. Questo modifica le larghezze nella riga e le altezze nella colonna.

Usa [Animazione](../animation.md) per organizzare quando vengono eseguite le azioni. I suoi parametri di spaziatura e riempimento utilizzano delle durate.

## Disporre gli elementi figli

Un elemento `Box` è trasparente per impostazione predefinita e impila i suoi elementi figli verticalmente. Un semplice `Box` occupa tutta la larghezza disponibile e ricava la propria altezza dai suoi figli. Usa `flex-row` per un flusso orizzontale o `flex-col` per un flusso flex verticale. Un flex box senza larghezza specifica si adatta ai propri contenuti entro la larghezza disponibile. Aggiungi `w-full` per riempire tale spazio.

| Attributi utili | Effetto |
| --- | --- |
| `gap-8`, `p-16` | Aggiungono spazio tra i figli o attorno ai contenuti. |
| `items-start`, `items-center`, `items-end` | Allineano i figli trasversalmente al flusso. |
| `justify-start`, `justify-center`, `justify-end`, `justify-between`, `justify-around` | Distribuiscono i figli lungo il flusso. |
| `grow`, `shrink`, `basis-80` | Controllano il modo in cui un figlio utilizza lo spazio disponibile. |
| `flex-wrap` | Inizia una nuova riga o colonna quando i figli esauriscono lo spazio. |

## Dimensionare e posizionare gli elementi

```ebi-demo-open
fn tile(width: Length, color: Color): Element {
    return <Box width={width} h-26 shrink-0 rounded-5 fill={color}/>
}

mut wrap_width = 100%

<Box w-94% p-12 gap-7 flex-col items-start rounded-xl bg-dark4
    x_align={Align.Center} y_align={Align.Center}>
    <Text text-sm fill="light1">Fixed, growing, and percentage widths</Text>
    <Box w-full h-42 p-6 gap-6 flex-row rounded-8 bg-dark3>
        <Box w-66 h-full shrink-0 rounded-5 bg-blue4 flex-row items-center justify-center>
            <Text text-sm fill="light1">66pt</Text>
        </Box>
        <Box basis-48 grow h-full rounded-5 bg-purple4 flex-row items-center justify-center>
            <Text text-sm fill="light1">Grow</Text>
        </Box>
        <Box w-28% h-full rounded-5 bg-green5 flex-row items-center justify-center>
            <Text text-sm fill="light1">28%</Text>
        </Box>
    </Box>
    <Text text-sm fill="light1">Wrapping fixed-width tiles</Text>
    <Box width={wrap_width} p-6 gap-6 flex-row flex-wrap rounded-8 bg-dark3>
        {tile(50pt, Color("blue3"))}
        {tile(66pt, Color("purple3"))}
        {tile(42pt, Color("orange3"))}
        {tile(58pt, Color("green3"))}
        {tile(46pt, Color("red3"))}
        {tile(62pt, Color("yellow3"))}
    </Box>
</Box>

wait(600ms)
animate(wrap_width, to=55%, duration=900ms, ease="smootherstep")
wait(600ms)
animate(wrap_width, to=100%, duration=900ms, ease="smootherstep")
```

Il primo riquadro mantiene la propria larghezza di 66 punti. Il secondo parte da una base di 48 punti e si espande nello spazio residuo. Il terzo parte dal 28% della larghezza del contenuto della riga. Nella seconda riga, `flex-wrap` sposta i riquadri su nuove righe man mano che il contenitore si restringe.

Usa `w-240` o `h-100` per impostare una dimensione in punti. Come in Tailwind, `w-full` è un'abbreviazione di `width={100%}`. Utilizza la larghezza del contenuto dell'elemento padre al netto del padding, oppure la larghezza dell'area di disegno per un elemento di primo livello. In una riga flex può restringersi per condividere lo spazio con gli elementi fratelli. Usa `shrink-0` quando l'elemento deve mantenere la sua larghezza completa.

Usa `width={60%}` per altre percentuali oppure `h-full` per riempire l'altezza impostata dell'elemento padre. Gli attributi espliciti prevalgono sulle classi di utilità.

Usa `x_align={Align.Center}` o `y_align={Align.End}` per allineare l'elemento stesso. `position={[x, y]}` lo sposta rispetto alla sua posizione. Un figlio con `absolute` può sovrapporsi agli elementi fratelli senza occupare spazio nel flusso. Per un riquadro ritagliato e scorrevole, vedi [Scorrimento](#scrolling).

## Materiali di superficie

Un `Box` accetta un parametro `material` insieme ai suoi consueti attributi di layout.
`corner_style="continuous"` attenua la transizione da ogni bordo dritto
verso l'angolo.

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
let glass = Material.glass(blur = 4pt, refraction = 14pt, tint = Color("yellow1").alpha(24%))
let press_example = <Box w-full h-108 rounded-18 corner_style="continuous" fill="purple5"/>
let highlight = sheen(sweep = sweep, shade = Color("dark4"), shine = Color("blue1"))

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
        <Text text-sm fill="light1">Press ripple</Text>
        {press_example}
    </Box>
    <Box flex-1 h-130 gap-6 flex-col>
        <Text text-sm fill="light1">Shader</Text>
        <Box w-full h-108 rounded-18 corner_style="continuous" material={Material.shader(shader = highlight)}/>
    </Box>
</Box>

<Animation flow="parallel">
    {press_example.ripple(tint = Color("purple1").alpha(85%), origin = [0.27, 0.58], grain = 0.65)}
    {animate(progress, to = 1, duration = 1.8s, ease = "linear")}
</Animation>
wait(350ms)
```

- `Material.glass` campiona quanto disegnato in precedenza nello stesso livello. Rifrange
  e sfoca lo sfondo. Il bordo illuminato e lo smusso più scuro rispondono alla
  luminosità dello sfondo colorato. Imposta `blur` sulla deviazione standard
  gaussiana in punti e `refraction` sulla curvatura massima in punti.
  Modifica il canale alfa della tinta per regolarne l'intensità.
- `Material.shader` esegue una funzione GPU direttamente sulla superficie del riquadro.
  Un argomento `sig` associato aggiorna lo shader al variare del segnale.
  Vedi [Funzioni GPU](../functions.md#gpu-functions) per i campi di `ShaderContext`.

### Carta

`Material.paper` mostra fibre sottili e un leggero rumore sfumato su un foglio
liscio. Imposta `color` per la tonalità di base del foglio, `grain` da 0 a 1 per
l'intensità della grana e `scale` da 0.01 a 100 per dimensionare la trama. La
finitura si muove e ruota insieme al proprio riquadro.

Imposta `seed` su un numero intero per ottenere un motivo ripetibile. I valori frazionari
fondono i motivi adiacenti. La carta blu qui sotto anima `seed` da 0
a 2 e viceversa.

```ebi-demo-open
let white = Material.paper()
let blue = Color("blue1")
mut seed = 0
sig blue_paper = Material.paper(color = blue, seed = seed)

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Paper</Text>
        <Box w-full h-144 rounded-4 material={white}/>
    </Box>
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Blue paper</Text>
        <Box w-full h-144 rounded-4 material={blue_paper}/>
    </Box>
    <Box flex-1 h-166 gap-6 flex-col>
        <Text text-sm fill="light1">Eggshell</Text>
        <Box w-full h-144 rounded-4 material={Material.eggshell(color = blue)}/>
    </Box>
</Box>

animate(seed, to = 2, duration = 3s, ease = "linear")
animate(seed, to = 0, duration = 3s, ease = "linear")
```

### Guscio d'uovo

`Material.eggshell` conferisce alla superficie una finitura fine e granulosa con una morbida
variazione tonale sotto i grani. Il campione a destra utilizza lo stesso blu della
carta accanto ad esso. La finitura a guscio d'uovo accetta gli stessi controlli `color`, `grain` e `scale`.

### Marmo

`Material.marble` disegna una pietra dalle venature morbide. `color` e `vein` utilizzano come valori predefiniti
`light1` e `light5` di Adwaita. `contrast` imposta l'intensità delle venature da 0 a 1 ed
è impostato in modo predefinito su 0.35. `scale` imposta la dimensione del motivo da 0.01 a 100, dove
valori più grandi producono una spaziatura più ampia. Le venature restano solidali al riquadro mentre questo
si muove o ruota.

```ebi-demo-open
let cool = Material.marble(color = Color("blue1"), vein = Color("blue5"), contrast = 0.65)

<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Marble</Text>
        <Box w-full h-128 rounded-8 material={Material.marble()}/>
    </Box>
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Blue marble</Text>
        <Box w-full h-128 rounded-8 material={cool}/>
    </Box>
</Box>
```

### Tratteggi

`Material.hatches` disegna fasci sovrapposti di sottili tratti d'inchiostro sopra il
riempimento del riquadro. Il valore predefinito inserisce 50 tratti ogni 100 punti, ciascuno largo 0.45 punti,
in direzioni variabili attorno a `45deg`. Modifica `density` per regolare
la spaziatura, `width` per regolare lo spessore e `length` per scalare i
fasci. `roughness` varia le direzioni dei tratti da 0 a 1. Imposta
`crosshatch = false` per un singolo insieme di direzioni.

```ebi-demo-open
let ink = Color("dark4").alpha(72%)
<Box w-full h-full p-12 gap-8 flex-row items-center fill="dark4">
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">Crosshatch</Text>
        <Box w-full h-128 rounded-8 fill="light2" material={Material.hatches(color = ink)}/>
    </Box>
    <Box flex-1 h-150 gap-6 flex-col>
        <Text text-sm fill="light1">One main angle</Text>
        <Box w-full h-128 rounded-8 fill="light2"
            material={Material.hatches(color = ink, crosshatch = false)}/>
    </Box>
</Box>
```

## Effetti ripple

`box.ripple()` riproduce un'onda di pressione transitoria sopra un riquadro. Parte da
`origin`, che per impostazione predefinita è il centro. Usa `[0, 0]` per l'angolo in alto a sinistra
o `[1, 1]` per quello in basso a destra. Imposta `tint` per cambiare il colore e
`grain=0` per rimuovere i luccichii lungo il bordo.

L'effetto predefinito dura `825ms` con pressione `fast_out_slow_in` di Android
e rilascio lineare. Imposta `duration` per scalare entrambe le fasi, oppure fornisci
`ease` per controllare l'onda lungo l'intero effetto. L'easing può essere un
nome come `"linear"` oppure un elemento scalare [Curve](../types/curves.md) che mappa
il tempo normalizzato sull'avanzamento dell'onda da 0 a 1.

## Scorrimento

Imposta `overflow` (oppure `overflow_x` e `overflow_y`) su un `Box` per ritagliare i figli
e animare la posizione di scorrimento:

- `"auto"` — mostra una barra di scorrimento quando il contenuto fuoriesce
- `"scroll"` — mostra sempre una barra di scorrimento
- `"hidden"` — ritaglia il contenuto e scorre in modo programmatico
- `"visible"` — consente ai figli di estendersi oltre il riquadro (entrambi gli assi devono essere `"visible"`)

```ebi-demo-open
fn Row(label: String, color: String): Element {
    return <Box shrink-0 p-12 rounded-lg fill={Color(color)}>
        <Text text-lg>{label}</Text>
    </Box>
}

let viewport = <Box w-54% h-52% flex-col p-10 gap-8 rounded-xl bg-card_bg_dark
    overflow-y-auto x_align={Align.Center} y_align={Align.Center}>
    {Row("01 · Start", "blue4")}
    {Row("02 · Keep going", "purple4")}
    {Row("03 · Almost there", "green5")}
    {Row("04 · End", "orange5")}
</Box>
viewport
wait(400ms)
viewport.scroll_to(y=100%, duration=1.3s, ease="smootherstep")
wait(400ms)
viewport.scroll_to(y=0%, duration=1.3s, ease="smootherstep")
```

```ebi-signature
view.scroll_to(
    to?: List<Length, 2> | List<Percent, 2>,
    x?: Length | Percent, y?: Length | Percent,
    line?: Number, range?: CodeRange,
    align: "nearest" | "start" | "center" | "end" = "nearest",
    duration: Duration = 300ms, ease: Easing = "spring"
): Animation
```

Usa `to` per entrambi gli assi, `x` o `y` per un singolo asse, oppure `line` / `range` con
[Code](../code.md) (i numeri di riga partono da 1). Imposta `scroll={offset}` su
più viste e anima `offset` con `animate(...)` per scorrerle in sincronia.
