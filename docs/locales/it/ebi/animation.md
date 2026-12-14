# Animazione

Ebi dispone le animazioni nel tempo nello stesso modo in cui un [Box](elements/box.md) dispone gli elementi nello spazio. Un'istruzione `Animation` pianifica i propri figli. I relativi `gap`, `padding` e `margin` accettano durate come `250ms`, mentre le forme continuano a usare punti o percentuali per le proprie posizioni.

```ebi-demo-open
fn caption(x: Percent, title: String): Element {
    return <Text font_size={12pt} font_weight={650} fill="light1" position={[x, 37%]}
        x_align={Align.Center} y_align={Align.Center}>{title}</Text>
}

let rise = [0%, -44%]
let fall = [0%, 44%]

fn bob(item: Element, leg: Duration): Animation {
    return <Animation flow="sequence">
        {item.shift(rise, duration=leg, ease="smootherstep")}
        {item.shift(fall, duration=leg, ease="smootherstep")}
    </Animation>
}

fn square(x: Percent, color: Color): Element {
    return <Box w-32 h-32 rounded-6 fill={color} position={[x, 16%]}
        x_align={Align.Center} y_align={Align.Center} />
}

let blue = square(-33%, Color("blue3"))
let violet = square(-11%, Color("purple3"))
let orange = square(11%, Color("orange2"))
let green = square(33%, Color("green3"))

<Animation>
    {caption(-33%, "Parallel")}
    {caption(-11%, "Sequence")}
    {caption(11%, "Offset")}
    {caption(33%, "Repeat")}
    {blue}{violet}{orange}{green}
</Animation>

<Animation duration={3s}>
    <Animation flow="parallel">
        {bob(blue, 950ms)}
        {blue.rotate_to(180deg, duration=1.9s, ease="linear")}
    </Animation>
    <Animation flow="sequence" padding={150ms} gap={180ms}>
        {violet.shift(rise, duration=650ms, ease="smootherstep")}
        <Animation margin_start={150ms}>
            {violet.rotate_to(180deg, duration=650ms, ease="linear")}
        </Animation>
        {violet.shift(fall, duration=650ms, ease="smootherstep")}
    </Animation>
    <Animation position_mode="absolute" offset={750ms}>
        {bob(orange, 650ms)}
    </Animation>
    {bob(green, 350ms).repeat(4)}
</Animation>
```

I quadrati blu e viola hanno azioni separate di movimento e rotazione. Il quadrato blu oscilla su e giù e ruota allo stesso tempo. Il quadrato viola sale, attende per la durata di `gap` più il margine iniziale della rotazione, ruota sul posto, poi torna giù. Il quadrato arancione inizia a `750ms`, mentre il quadrato verde esegue quattro brevi cicli. Prova a cambiare il `gap` del quadrato viola a `0ms` o l'`offset` del quadrato arancione a `1s`.

## Flusso e spaziatura

| Controllo | Effetto sulla sequenza |
| --- | --- |
| `flow="parallel"` | Per impostazione predefinita i figli vengono eseguiti insieme. Ciascuno ha la propria durata. Un gruppo con dimensionamento automatico assume la durata dell'intervallo nel flusso più lungo più il proprio padding. |
| `flow="sequence"` | I figli vengono riprodotti in ordine. Anche le istruzioni di animazione di livello superiore vengono riprodotte in ordine. |
| `gap` | Inserisce tempo tra figli adiacenti in una sequenza. |
| `padding`, `padding_start`, `padding_end` | Riservano tempo all'inizio e alla fine di un gruppo. `padding` imposta entrambi i lati e gli attributi specifici per lato possono sovrascriverlo. |
| `margin`, `margin_start`, `margin_end` | Riservano tempo attorno a un figlio nel flusso del proprio genitore. `margin` imposta entrambi i lati. |
| `wait(500ms)` | Aggiunge una pausa esplicita come figlio o istruzione di livello superiore. |

Annida i due flussi per costruire sequenze indipendenti all'interno di un unico gruppo parallelo. Nella demo, i movimenti verso l'alto e verso il basso del quadrato blu formano una sequenza, mentre la sua rotazione viene eseguita in parallelo.

## Allineare il lavoro in una durata fissa

Imposta la `duration` di un gruppo per assegnargli una finestra temporale. Usa `justify` per distribuire il tempo libero all'interno di tale finestra, dopo padding, gap e margini. Ogni quadrato qui sotto ha la stessa salita, lo stesso ritorno e la stessa finestra di tre secondi.

```ebi-demo-open
type Alignment = "start" | "center" | "end" | "between" | "around" | "evenly"

fn compare(x: Percent, mode: Alignment): Animation {
    let tile = <Box w-22 h-22 rounded-5 bg-blue3 position={[x, 20%]}
        x_align={Align.Center} y_align={Align.Center} />
    return <Animation>
        <Text font_size={10pt} fill="light1" position={[x, 39%]}
            x_align={Align.Center} y_align={Align.Center}>{mode}</Text>
        {tile}
        <Animation flow="sequence" duration={3s} justify={mode}>
            {tile.shift([0%, -50%], duration=550ms, ease="smootherstep")}
            {tile.shift([0%, 50%], duration=550ms, ease="smootherstep")}
        </Animation>
    </Animation>
}

<Animation>
    {compare(-40%, "start")}
    {compare(-24%, "center")}
    {compare(-8%, "end")}
    {compare(8%, "between")}
    {compare(24%, "around")}
    {compare(40%, "evenly")}
</Animation>
```

- `start`, `center` ed `end` posizionano la sequenza come un blocco unico. Nel flusso parallelo, `center` ed `end` allineano individualmente ciascun figlio rispetto alla finestra.
- `between` colloca tutto il tempo libero tra i movimenti, quindi quel quadrato rimane più a lungo in alto.
- `around` assegna ai bordi esterni la metà del tempo libero rispetto allo spazio tra i movimenti. `evenly` assegna a ciascuno spazio la stessa quota.

## Dimensionare, spostare e ritagliare un gruppo

| Controllo | Effetto sulla sequenza |
| --- | --- |
| `duration="auto"` | Impostazione predefinita. Misura i figli nel flusso del gruppo. |
| `duration="match_parent"` | Usa la durata del contenuto del genitore vincolato dopo il padding e i margini del figlio. Assegna al genitore una durata fissa o una durata risolta dal proprio genitore. |
| `offset` | Anticipa o posticipa un figlio rispetto all'inizio pianificato. Un figlio relativo mantiene la propria posizione originale nella sequenza. |
| `position_mode="absolute"` | Posiziona un figlio a partire dall'inizio del contenuto del genitore, più il relativo offset e il margine iniziale. Occupa tempo nullo nel flusso del genitore. |
| `overflow="hidden"` | Impostazione predefinita. Ritaglia le azioni dei figli alla finestra del gruppo. Un movimento ritagliato mantiene il valore raggiunto al limite. |
| `overflow="visible"` | Consente ai figli di continuare l'esecuzione oltre la finestra del gruppo, entro eventuali limiti temporali esterni. |

Il quadrato blu utilizza l'intera finestra con padding per salire e scendere. La salita del quadrato viola inizia `250ms` prima nella sua sequenza, mentre il ritorno mantiene il proprio inizio originale. Il quadrato arancione si blocca a metà discesa quando il suo gruppo termina. Il quadrato verde completa lo stesso movimento perché il suo gruppo consente l'overflow.

```ebi-demo-open
fn marker(x: Percent, color: Color): Element {
    return <Box w-30 h-30 rounded-6 fill={color} position={[x, 18%]}
        x_align={Align.Center} y_align={Align.Center} />
}

fn caption(x: Percent, title: String): Element {
    return <Text font_size={12pt} fill="light1" position={[x, 39%]}
        x_align={Align.Center} y_align={Align.Center}>{title}</Text>
}

let blue = marker(-33%, Color("blue3"))
let purple = marker(-11%, Color("purple3"))
let orange = marker(11%, Color("orange2"))
let green = marker(33%, Color("green3"))
let rise = [0%, -46%]
let fall = [0%, 46%]

fn round_trip(item: Element, clipping: "hidden" | "visible"): Animation {
    return <Animation flow="sequence" duration={1.5s} overflow={clipping}>
        {item.shift(rise, duration=1s, ease="linear")}
        {item.shift(fall, duration=1s, ease="linear")}
    </Animation>
}

<Animation>
    {caption(-33%, "Fill time")}
    {caption(-11%, "Start early")}
    {caption(11%, "Clip")}
    {caption(33%, "Overflow")}
    {blue}{purple}{orange}{green}
</Animation>

<Animation duration={3s} padding={250ms}>
    <Animation duration="match_parent" target={blue}>
        <MoveTo to={Curve(points=[[-33%, 18%], [-33%, -28%], [-33%, 18%]])}
            duration="match_parent" ease="linear" />
    </Animation>
    <Animation flow="sequence" padding_start={250ms} gap={150ms}>
        <Animation offset={-250ms}>
            {purple.shift(rise, duration=750ms, ease="linear")}
        </Animation>
        {purple.shift(fall, duration=750ms, ease="linear")}
    </Animation>
    {round_trip(orange, "hidden")}
    {round_trip(green, "visible")}
</Animation>
```

## Riutilizzare e ripetere un piano

Assegna un'istruzione `Animation` a una variabile o restituiscila da una funzione, quindi posizionala dove desideri che venga riprodotta. La funzione `bob` della demo restituisce una sequenza. `bob(green, 350ms).repeat(4)` la riproduce quattro volte insieme agli altri oggetti. Usa `.repeat(forever)` per un ciclo positivo e finito che continua a essere eseguito. Una finestra contenitore fissa può ritagliare un ciclo indefinito. Usa `wait(forever)` per mantenere indefinitamente il fotogramma corrente.

## Metodi di animazione

Chiama questi metodi su un elemento o su una lista di elementi. Un'azione mostra la propria destinazione quando inizia. Mostra un elemento visivo prima inserendo il suo nome o XML direttamente nello script oppure come figlio di un'istruzione `Animation`. Imposta `duration` ed `ease` secondo necessità. La durata predefinita è `300ms`. Il movimento usa per impostazione predefinita `"spring"`, mentre dissolvenza, riempimento e comparsa usano `"smootherstep"`.

| Metodo | Effetto |
| --- | --- |
| `move_to([x, y])`, `shift([dx, dy])` | Imposta una posizione o aggiunge uno spostamento. Usa lunghezze o percentuali. |
| `rotate_to(angle)`, `scale_to(number)` | Ruota o ridimensiona. Un `Box` ruota attorno al centro del proprio rettangolo di layout risolto. |
| `fill_to(color)` | Cambia il riempimento. |
| `fade_in()`, `fade_out()` | Anima l'opacità. |
| `create()`, `uncreate()` | Disegna o cancella un contorno vettoriale. |
| `write()`, `unwrite()` | Traccia e riempie oppure cancella un contorno. |
| `grow_from_center()`, `shrink_to_center()` | Ridimensiona un elemento a dimensione fissa, centrato e non ruotato. |
| `expand_x(origin=50%)`, `stretch_x_to(number, origin=50%)` | Rivela o ridimensiona orizzontalmente a partire da un'origine. |
| `ripple()` | Riproduce un [effetto onda alla pressione](elements/box.md#ripple-effects) su un Box. La durata predefinita è `825ms`. |

Usa `animate(input, to=value, duration=1s)` per modificare una [variabile mutabile](variables.md). Passa `curve=` per animare tramite [fotogrammi chiave](types/curves.md).

## Verifiche visive

Usa `assert(inside_canvas(card), at=1s)` per individuare un elemento fuori dallo schermo. Altre relazioni includono `above`, `below`, `left_of`, `right_of`, `contains`, `overlaps`, `disjoint` e `touches`. Ad esempio, `always(one.above(two))` verifica l'intera animazione.
