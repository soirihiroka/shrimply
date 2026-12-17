# Layout

`Box` è il contenitore di layout generico e il rettangolo arrotondato di Ebi. Dispone gli elementi figli tramite flusso flexbox, ritaglia e fa scorrere i contenuti in eccesso e condivide le utility di tipografia, overflow e dimensionamento con [Testo e font](layout/text.md), [Codice](code.md) e [Matematica (TeX)](layout/tex.md).

Per le finiture di superficie (`Material.*`) e gli `Effect` pixel su GPU applicati ai riquadri, consulta [Materiali ed effetti](graphics/materials-and-effects.md). Per disporre le azioni nel tempo usando lo stesso modello di flusso, consulta [Animazione](animation.md).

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


## Disporre gli elementi figli

Un semplice `Box` è trasparente, riempie la larghezza disponibile e impila i propri figli verticalmente. Aggiungendo `flex-row` (o `flex`) si passa al flusso flex orizzontale, mentre `flex-col` passa al flusso flex verticale. Un contenitore flex senza larghezza esplicita si restringe per adattarsi al proprio contenuto; aggiungi `w-full` quando deve estendersi sull'intero genitore.

| Utility o attributo | Effetto |
| --- | --- |
| `flex-row` (`flex`), `flex-col` | Direzione flex orizzontale o verticale (`flex_direction`). |
| `gap-8`, `p-16` | Spazio tra gli elementi figli (`gap`) o interno al riquadro (`padding`). |
| `items-start`, `items-center`, `items-end` | Allineamento lungo l'asse trasversale (`align={Align.Center}`). |
| `justify-start`, `justify-center`, `justify-end`, `justify-between`, `justify-around` | Distribuzione lungo l'asse principale (`justify={Justify.SpaceBetween}`). |
| `grow`, `grow-0`, `shrink`, `shrink-0`, `basis-80`, `flex-1`, `flex-none` | Crescita, restringimento e dimensione iniziale sull'asse principale (`flex_grow`, `flex_shrink`, `flex_basis`). |
| `flex-wrap` | Manda a capo gli elementi figli su righe aggiuntive quando lo spazio finisce (`wrap=true`). |

## Dimensionare, allineare e posizionare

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

- `w-240` e `h-100` impostano le dimensioni in punti. `w-full` e `h-full` si espandono al `100%` dell'area di contenuto del genitore (o della tela al livello superiore); aggiungi `shrink-0` in una riga flex per evitare il restringimento. Anche le utility percentuali come `w-28%` funzionano direttamente sui tag.
- `x_align={Align.Center}` e `y_align={Align.End}` ancorano un elemento all'interno del proprio spazio, mentre `position={[x, y]}` lo sposta di lunghezze o percentuali.
- `absolute` (`position_mode="absolute"`) sovrappone un elemento senza riservare spazio nel flusso del genitore (`relative` è il valore predefinito).
- Chiama `bg(Color("dark5"))` (anche con un colore reattivo `sig`) per impostare il colore di sfondo della scena; usa `bg(Color("transparent"))` per la composizione trasparente sopra le tracce inferiori in Shrimply.

## Utility di stile

I tag XML accettano attributi di utilità concisi che si traducono direttamente in parametri tipizzati dell'elemento. Gli attributi espliciti `name={value}` sovrascrivono sempre i valori predefiniti delle utility.

| Categoria | Utility | Corrisponde a |
| --- | --- | --- |
| Preset di superficie | `card`, `raised`, `pill`, `suggested`, `destructive` | `radius`, `fill` e `padding` preconfigurati (`card` = raggio/padding da 12pt su `card_bg_dark`; `pill` = raggio completo + padding da 8pt). |
| Raggio degli angoli | `rounded-none`, `rounded-sm` (4pt), `rounded` (8pt), `rounded-lg` (12pt), `rounded-xl` (18pt), `rounded-full`, `rounded-N` | `radius` in punti (o `"full"`). Combina con `corner_style="continuous"` su `Box` per angoli squircle. |
| Riempimento e gradienti | `bg-COLOR`, `bg-linear-to-{t,tr,r,br,b,bl,l,tl}` + `from-*` / `via-*` / `to-*` | `fill` uniforme o `LinearGradient`; vedi [Colori e gradienti](graphics.md#linear-gradients). |
| Bordi | `border` (1pt), `border-N`, `border-COLOR` | `border_width` in punti e `border_color`. |
| Dimensioni e spaziatura | `w-N`, `w-N%`, `w-full`, `h-N`, `h-N%`, `h-full`, `basis-N`, `p-N`, `gap-N` | `width`, `height`, `flex_basis`, `padding` e `gap`. |
| Tipografia | `text-sm` (12pt), `text-base` (16pt), `text-lg` (20pt), `text-xl` (24pt), `title` (32pt), `text-COLOR` | `font_size` e `fill` del testo; vedi [Testo e font](layout/text.md). |
| Ritorno a capo e overflow | `whitespace-*`, `wrap-*`, `overflow-*`, `overflow-x-*`, `overflow-y-*` | Regole di ritorno a capo del testo e ritaglio dello scorrimento. |

## Overflow e scorrimento

Imposta `overflow` (o `overflow_x` e `overflow_y`) su un `Box` per ritagliare i figli e animare gli offset di scorrimento:

- `"auto"`: mostra una barra di scorrimento quando il contenuto supera i limiti
- `"scroll"`: mostra sempre una barra di scorrimento
- `"hidden"`: ritaglia il contenuto e scorre programmaticamente senza barra di scorrimento
- `"visible"`: permette ai figli di estendersi oltre il riquadro (entrambi gli assi devono essere `"visible"`)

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

Passa `to` per entrambi gli assi, `x` o `y` per un singolo asse, oppure `line` / `range` su un blocco [Codice](code.md) (numeri di riga basati su 1). Associa `scroll={offset}` a più viste e anima `offset` con `animate(...)` per farle scorrere in sincronia.

## Ancoraggi e interrogazioni di layout

Usa `Attach` per mantenere una didascalia, un badge o un'etichetta ancorati a un altro elemento mentre si sposta, cambia dimensione o ruota:

```ebi-signature
Attach(
    target: Element,
    child: Element,
    at: List<Percent, 2> = [50%, 50%],
    origin: List<Percent, 2> = [50%, 50%],
    offset: List<Length, 2> = [0pt, 0pt]
): Element
```

`Attach(card, badge, at=[50%, 0%], origin=[50%, 100%], offset=[0pt, -6pt])` posiziona il centro inferiore di `badge` 6 punti sopra il centro superiore di `card` usando i suoi limiti allineati agli assi dopo il layout e la rotazione (escludendo i figli che traboccano) e monta entrambi gli elementi. Lascia `child.position` a zero e anima `offset` per il movimento relativo. Per una demo interattiva che combina `Attach` con una videocamera 2D panoramica, consulta [Scene 2D e 3D](elements/scenes.md#2d-scenes-and-cameras).

Per ispezionare la geometria statica iniziale del layout prima del montaggio (escludendo le tracce di animazione):

| Funzione | Restituisce |
| --- | --- |
| `element_bounds(item, within=group)` | Punti `{min, max}` relativi al centro della tela. |
| `element_anchor(item, at=[50%, 50%], within=group)` | Punto a un ancoraggio percentuale sui limiti di `item`. |
| `local_to_world(item, point, within=group)` | Converte dalle coordinate locali di `item` (origine in alto a sinistra su `Box`) alle coordinate della tela. |
| `world_to_local(item, point, within=group)` | Conversione inversa dalle coordinate della tela alle coordinate locali di `item`. |

Omettendo `within`, `item` viene disposto in isolamento.
