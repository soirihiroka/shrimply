# Variabili

```ebi-demo-open
mut level = 0.25
let track_width = 252pt
sig bar_width = track_width * level
sig diameter = 32pt + 88pt * level
sig angle = 180deg * level

<Box flex-col items-center gap-12 x_align={Align.Center} y_align={Align.Center}>
    <Box width={track_width} h-120>
        <Box absolute width={diameter} height={diameter} rounded-full bg-green3
            position={[-25%, 0%]} x_align={Align.Center} y_align={Align.Center} />
        <Box absolute w-84 h-54 rounded-6 bg-orange2 rotation={angle}
            position={[25%, 0%]} x_align={Align.Center} y_align={Align.Center} />
    </Box>
    <Text font_size={36pt} font_weight={650} fill="light1">{level:.0%}</Text>
    <Box width={track_width} h-8 rounded-full bg-dark3>
        <Box absolute width={bar_width} h-full rounded-full bg-blue3
            x_align={Align.Start} y_align={Align.Center} />
    </Box>
</Box>

animate(level, to=0.9, duration=1.4s, ease="smootherstep")
animate(level, to=0.25, duration=1.4s, ease="smootherstep")
```


## Binding e reattività

Ebi dispone di tre forme di binding:

- `let` cattura un'istantanea immutabile di un valore così com'è in quel momento.
- `mut` crea un input mutabile che puoi riassegnare o pilotare con `animate(...)`.
- `sig` definisce un segnale reattivo derivato da altri input che si aggiorna
  automaticamente ogni volta che tali input cambiano.

I nomi standard sono protetti e mascherare un binding di uno scope esterno costituisce un errore.

Gli attributi degli elementi mantengono espressioni attive. Usa `let saved = level` quando ti serve
un'istantanea anziché una dipendenza attiva. Le espressioni dei segnali devono essere pure e
due animazioni non possono scrivere contemporaneamente nello stesso input `mut`.

Per passare e restituire segnali attivi nelle funzioni, consulta
[Parametri e valori restituiti dei segnali](functions.md#signal-parameters-and-returns).
Per l'animazione dei segnali tramite fotogrammi chiave, consulta [Curve](types/curves.md).

## Input riflessi

`reflect(default, key=..., label=...)` espone un input di runtime tipizzato a livello di
modulo in modo che i valori possano essere regolati nell'ispettore di Shrimply, nel playground
del browser o tramite la [CLI](cli.md#reflected-input-overrides):

```ebi-demo
let title = reflect("Opening titles")
let accent = reflect(Color("blue3"), key="palette.accent", label="Accent Color")
let max_lines: Option<Number> = reflect(None)
let opacity: Percent<0%, 100%, 5%> = reflect(50%)
let style = { fill=reflect(Color("light1")), radius=reflect(12pt) }
{title=title, colors=[accent, style.fill], max_lines=max_lines, opacity=opacity, style=style}
```


### Tipi numerici e con unità vincolati

`Percent<0%, 100%, 5%>` dichiara un minimo inclusivo, un massimo inclusivo e il
passo del controllo dell'ispettore in quest'ordine. Tutti e tre gli argomenti utilizzano l'unità del tipo di base; ad esempio, `Number<0.25, 3, 0.05>` per la velocità di riproduzione o
`Duration<0s, 2s, 50ms>` per un ritardo. Un valore esplicito come `53%` resta
valido all'interno dei limiti ed Ebi verifica i limiti sia sui valori predefiniti sia sulle sovrascritture.

Nomina uno qualsiasi degli argomenti per impostarlo in modo indipendente. Ad esempio,
`Length<step=1pt>` mantiene la lunghezza senza limiti e assegna al relativo controllo dell'ispettore
un incremento di 1 pt. `Length<12pt, step=1pt>` imposta anche un minimo.
I limiti e gli incrementi omessi utilizzano le impostazioni del tipo di base.

### Regole di riflessione

- Le chiavi predefinite sono `relative/file.ebi::variable_name` (più i percorsi dei campi annidati
  come `style.fill`). Imposta una `key="..."` esplicita per mantenere stabili le sovrascritture salvate
  anche in caso di rinomina delle variabili; le chiavi duplicate causano un errore.
- `reflect` deve essere eseguito una sola volta nell’ambito del modulo, al di fuori di funzioni ausiliarie, cicli e rami condizionali. In una dichiarazione `sig` deve costituire l’intero inizializzatore; sposta i calcoli in un segnale separato.

### Condividere valori tra clip

In Shrimply, `let gain = reflect(100)` fornisce alla clip una costante modificabile. Usa `sig level = reflect(0.25)` quando l’input deve accettare anche una connessione. Il valore predefinito fornisce il valore locale finché non lo sovrascrivi o colleghi una sorgente.

Anteponi `export` a un `let` o `sig` di livello superiore per offrire il suo valore ad altre clip. Ad esempio, questa scena esporta un numero variabile e un colore modificabile.

```ebi
export let accent = reflect(Color("red"))
mut progress = 0
export sig wave = progress * 0.5
<Box w-100 h-100 fill={accent} opacity={wave}/>
animate(progress, to=1, duration=2s)
```

Nell’ispettore **Signals** della clip ricevente, seleziona un’esportazione compatibile dal menu **source** dell’input. Il menu elenca le scene e le [espressioni di proprietà](expressions.md) nella stessa sequenza ed esclude le connessioni che creerebbero un ciclo. Shrimply campiona la sorgente al tempo corrente della sequenza usando l’orologio della clip sorgente. Scegli **Local** per disconnettere e recuperare il valore locale. Un’esportazione mancante appare come **Unavailable** finché non la disconnetti o scegli una sostituzione.
