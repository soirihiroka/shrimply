# Funzioni

Assegna a una funzione parametri tipizzati e un tipo di ritorno, quindi chiamala per nome o
con la [sintassi a tag XML](syntax.md#xml-tag-syntax).

```ebi-demo
fn double(value: Number): Number { return value * 2 }
double(21)
```

Le funzioni generiche supportano valori predefiniti per i parametri di tipo (`<T = Data>`) e
vincoli (`<T: Numeric>`). Passa gli argomenti di tipo nell'ordine di dichiarazione
oppure nominali, come in `choose<Right = String>(...)`. Gli argomenti posizionali
precedono quelli nominali. Un argomento di tipo omesso può comunque essere inferito o usare
il valore predefinito dichiarato. Anche gli alias di tipo generici accettano argomenti nominali.

## Funzioni pure e capacità

Le funzioni sono pure per impostazione predefinita: possono leggere i propri argomenti, i valori
`let` esterni immutabili e le funzioni ausiliarie pure, oltre a poter modificare variabili locali temporanee.
Leggere o scrivere lo stato esterno, accettare segnali live o eseguire letture
esterne richiede capacità esplicite nella dichiarazione:

```ebi
let offset = 2
fn double(value: Number): Number { return value * 2 + offset }

mut count = 0
fn<ref> current_count(): Number { return count }
fn<mut, ref> increment(): Unit { count = count + 1 }
fn introduction(): Animation { return wait(2s) }
```

- `mut` consente parametri mutabili e scritture osservabili.
- `sig` consente parametri di tipo segnale live e valori di ritorno di tipo segnale.
- `ref` consente la lettura di stato esterno mutabile o di segnale, oppure di risorse esterne.

Le capacità fanno parte del tipo di una funzione (come `fn (value: Number): Number`
o `fn<ref> (): Number`), e il chiamante deve consentire ogni capacità richiesta dalle
funzioni chiamate. La funzione booleana `assert(condition, message=...)` e le query sui dati
in sola lettura sono pure.

## Parametri e valori di ritorno di tipo segnale

Un parametro normale campiona il valore corrente al momento della chiamata. Contrassegna un parametro
e il tipo di ritorno con `sig` (e assegna alla funzione la capacità `<sig>`) per
mantenere i valori live:

```ebi
fn<sig> twice(sig value: Number): sig Number {
    return value * 2
}

mut count = 1
sig doubled = twice(count)
let saved = doubled
count = 2
assert(doubled == 4)
assert(saved == 2)
```

Un parametro `sig` accetta anche costanti. Scrivi `: sig List<Number>` per restituire
una lista live.

## Funzioni anonime

Le funzioni anonime usano la stessa sintassi per parametri tipizzati e tipi di ritorno e catturano
i binding lessicali:

```ebi-demo
let double = fn (value: Number): Number { return value * 2 }
let answers = [1, 2, 3].map(fn (value: Number): Number {
    return double(value)
})
answers
```

## Applicazione parziale

Fornisci uno o più argomenti nominali a una funzione a clausola singola lasciando
aperto almeno un argomento obbligatorio per creare una nuova funzione per i parametri
rimanenti. Ebi esegue immediatamente il controllo dei tipi sugli argomenti associati. Una volta forniti tutti gli
argomenti obbligatori, Ebi chiama la funzione e riempie eventuali parametri opzionali
omessi con i relativi valori predefiniti.

```ebi-demo
fn shift(value: Number, offset: Number): Number {
    return value + offset
}

let plus_two = shift(offset = 2)
let operations = { shift = plus_two }
let values = [1, 2, 3].map(operations.shift)
values
```

Gli argomenti associati ordinari vengono campionati alla creazione della funzione parziale,
mentre i parametri `sig` associati rimangono live. Le funzioni parziali possono essere passate come
argomenti, restituite, memorizzate in record o liste oppure passate a
[funzioni GPU](#gpu-functions).

## Clausole di funzione con guardia

Una funzione può dichiarare più clausole disgiunte selezionate tramite letterali stringa o
raffinementi numerici:

```ebi-demo
fn delay(time: "1s"): Duration { return 1s }
fn delay(time: "2s"): Duration { return 2s }

fn repetitions(count: Int < 1): Duration { return 0s }
fn repetitions(count: Int >= 1): Duration { return count * 1s }

delay("1s") + repetitions(3)
```

`Int` è un raffinamento intero di `Number`. I confronti richiedono unità corrispondenti
(come `Duration <= 1s`). I domini delle clausole devono essere dimostrabilmente disgiunti: le clausole
sovrapposte causano un errore di compilazione anziché essere risolte in base all'ordine nel sorgente.

## Documentazione delle funzioni

Inserisci righe di commento consecutive con `#` o `##` direttamente sopra la dichiarazione di una funzione
per documentarla. Il language server renderizza il riepilogo Markdown al passaggio del cursore,
nel completamento e nell'aiuto alla firma. Usa `@param` per i parametri, `@returns` per il
risultato e `@example` per gli esempi:

```ebi
## Offset a position by the scene margin.
## @param position - The original horizontal position.
## @returns The position with the margin added.
fn inset(position: Length): Length { return position + 8pt }
```

Scrivi commenti di documentazione separati sopra le clausole di overload per descrivere ciascuna clausola.

## Funzioni GPU

Una funzione Ebi che accetta `ctx: ShaderContext` e restituisce un `Color` può essere eseguita
sulla GPU per singolo texel tramite `ShaderTexture` o `Material.shader`. Usa
l'[applicazione parziale](#partial-application) per associare per nome uniform e parametri `sig`
live:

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
let ripple_shader = rings(phase = phase, shadow = Color("dark4"), tint = Color("blue1"))
let plasma_shader = plasma(phase = phase)

<Box w-full h-full p-14 gap-10 flex-row fill="#11141D">
    <Box flex-1 h-full p-8 rounded-lg fill="#202638">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader = ripple_shader)}/>
    </Box>
    <Box flex-1 h-full p-8 rounded-lg fill="#302331">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader = plasma_shader)}/>
    </Box>
</Box>
animate(progress, to = 1, duration = 6s, ease = "linear")
```

### `ShaderContext` e sottoinsieme supportato

- `ctx.u`, `ctx.v` e `ctx.uv` forniscono coordinate normalizzate a partire dall'angolo in alto a sinistra.
- `ctx.resolution` fornisce la dimensione della texture in pixel, `ctx.aspect` è la larghezza
  divisa per l'altezza e `ctx.dpi` fornisce il valore DPI della viewport.
- Gli argomenti associati rimangono controllati per tipo; i parametri `sig` associati vengono campionati a ogni
  fotogramma e aggiornano automaticamente la texture GPU.
- Ometti `size` su `ShaderTexture` per far corrispondere le dimensioni in pixel del fotogramma `Image`,
  oppure passa `size` per una [Texture](types/textures.md) a risoluzione fissa.
- Tipi di input associati supportati: `Number` senza unità, `Bool`, `Color` e
  liste numeriche di dimensione fissa.
- Costrutti supportati nel corpo: aritmetica, confronti, `let`, `if`, `return`,
  indicizzazione costante di liste, `Rgb`, letterali `Color`, letture dei canali RGB, funzioni
  matematiche supportate e chiamate dirette a funzioni ausiliarie pure. La valutazione su GPU usa float
  a 32 bit; restituisci canali colore normalizzati e finiti.

### Matematica su CPU e GPU

Il codice Ebi ordinario e gli shader di texture, materiali, vertici e frammenti condividono
operazioni scalari e vettoriali. Le operazioni scalari includono `fract`, `lerp`,
`smoothstep`, `clamp` e la trigonometria. Le operazioni vettoriali includono `dot`,
`norm`, `normalize` e `cross`. Usa liste a lunghezza fissa da due a quattro
numeri per i vettori shader e di tre numeri per `cross`. La normalizzazione di un vettore
nullo restituisce zero.

Entrambe le funzioni di rumore a gradiente accettano una `List<Number, 2>` di due elementi e restituiscono
`[value, dx, dy]`, dove `dx` e `dy` sono le derivate parziali analitiche
rispetto alle coordinate di input. Usale nel codice Ebi ordinario e negli shader
di vertici e frammenti delle mesh.

| Funzione | Reticolo e interpolazione |
| --- | --- |
| `perlin_noise([x, y])` | Rumore di Perlin migliorato con interpolazione quintica su reticolo quadrato. |
| `simplex_noise([x, y])` | Rumore a gradiente Simplex con attenuazione radiale su reticolo triangolare. |

### Esporta WGSL

`shader_wgsl(shader = ripple_shader)` restituisce il codice sorgente compute WGSL generato
senza eseguire un passaggio GPU. Un host WebGPU associa una texture di archiviazione RGBA8 al
gruppo 0 binding 0 ed esegue il dispatch in gruppi di lavoro 8×8. Il binding 1 è un buffer di float
a 32 bit compattato in sola lettura che inizia con il DPI seguito dagli argomenti associati agli
offset indicati nel sorgente generato (`Bool` usa 0/1; `Color` usa
canali sRGBA non premoltiplicati).
