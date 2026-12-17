# Espressioni delle proprietà

Usa il pulsante codice accanto a una proprietà nell'ispettore per controllarla con
[Ebi](syntax.md). L'espressione riceve il valore `value` normale o con fotogrammi chiave
della proprietà e viene valutata al tempo corrente della clip; l'espressione finale produce
il nuovo valore.

```ebi
value + sin(t)
```

Per i completamenti AI in linea durante la modifica delle espressioni su desktop, consulta l'[integrazione con GitHub Copilot](../editor/integrations/copilot.md).

## Scrivere espressioni

Usa `return` quando uno script si dirama. Le parentesi attorno alle condizioni sono facoltative:

```ebi
if t < 1s {
    return value
} else if t < 2s {
    return value * 2
}
value * 3
```

Usa `condition ? yes : no` per scegliere un valore; viene eseguito solo il ramo selezionato:

```ebi
t < 1 ? 0 : 100
```

Le espressioni di proprietà supportano matematica, liste, funzioni tipizzate, variabili locali e [valori condivisi](variables.md#sharing-values-between-clips). La costruzione di scene, la pianificazione di animazioni, la lettura di risorse e le importazioni richiedono una [scena Ebi](elements.md).

Ad esempio, inserisci questa espressione su **Position**. In **Signals**, imposta **Gain** sulla distanza desiderata e scegli un’esportazione numerica come `wave` per **Level source**. Con i valori predefiniti locali la clip si sposta di 25 pixel verso destra. Altre espressioni e scene possono usare `offset` come sorgente.

```ebi
sig level = reflect(0.25)
let gain = reflect(100)
export sig offset = level * gain
value + [offset, 0]
```

Per condividere una proprietà numerica con fotogrammi chiave senza modificarla, scrivi `export sig amount = value` nella prima riga e `value` nell’ultima riga.

## Valori delle proprietà

* I numeri espongono `value` e `x`.
* I vettori 2D e 3D espongono `value` come una lista numerica di dimensione fissa e forniscono
  `x`, `y` e (per il 3D) `z`. Restituisci una lista della stessa dimensione.
* I colori espongono un `Color` e i canali `r`, `g`, `b` e `a` in `0..1`. Restituisci
  un colore Ebi come `Rgb(r, g, b, alpha=0.5)` o `Hsv(120deg, 0.8, 1)`.
* I valori booleani e il testo restituiscono `Bool` e `String`. Per una scelta discreta, restituisci
  la chiave dell'opzione corrispondente come stringa.

Somma direttamente un vettore a una posizione animata:

```ebi
value + [0, sin(t * 4) * 20]
```

## Valori del progetto e tempo

* `t` è il tempo dell'espressione della clip (`time` e `local_t` sono alias). Questi
  valori e `duration` usano il tipo esatto `Duration` di Ebi, che viene convertito in
  secondi quando viene usato come `Number`.
* `fps` è la frequenza fotogrammi effettiva con il tipo esatto `Rate`; moltiplicando una
  durata per `fps` si ottiene un numero di fotogrammi.
* `canvas_width` e `canvas_height` forniscono le dimensioni dell'area di lavoro del progetto.
  `media_width` e `media_height` (alias `source_width` / `source_height`)
  forniscono le dimensioni della sorgente oppure ripiegano su quelle dell'area di lavoro.
* `seed` è un intero deterministico per l'elemento e il tempo correnti.

`frame_index(t, fps)` restituisce l'indice del fotogramma che lo contiene.
`timecode(frame, fps, drop_frame=false)` formatta un fotogramma non negativo come timecode
SMPTE e `timecode_parts` restituisce `{hours, minutes, seconds, frames}`:

```ebi
timecode(frame_index(t, fps), fps, drop_frame=true)
```

## Matematica e audio

`sin`, `cos` e `tan` accettano radianti o un angolo come `45deg`.
`lerp(a, b, progress)` interpola numeri o liste numeriche corrispondenti. `trunc`
scarta la parte frazionaria di un numero.

`random()` restituisce un campione deterministico in `[-1, 1)`. `shake()` produce
un rumore morbido al tempo corrente: passa una fase adimensionale per controllarne la velocità
e seed distinti per assi indipendenti:

```ebi
let phase = t * 8
value + [shake(phase, 0), shake(phase, 1)] * 12
```

`vol()` restituisce l'ampiezza di picco corrente dell'intero mix audio in `0..1`.
`vol([0, 2])` seleziona le tracce audio con indice a partire da zero. `mouth()` e `mouth([0, 2])`
seguono le stesse regole di selezione delle tracce; consulta [Sincronizzazione labiale](lip-sync.md).

## Errori

Quando un'espressione è vuota, disabilitata, fallisce o restituisce il tipo errato,
Shrimply ripiega sul valore normale o con fotogrammi chiave della proprietà.
