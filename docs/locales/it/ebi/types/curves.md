# Curve

```ebi-demo-open
let route = Curve(keys=[
    Keyframe(time=0s, value=-138pt, interpolation="linear"),
    Keyframe(time=1s, value=0pt),
    Keyframe(time=2s, value=138pt),
    Keyframe(time=3s, value=-138pt)
])
mut position_x = -138pt
let track = <Box w-300 h-4 rounded-full bg-dark3 x_align={Align.Center} y_align={Align.Center}/>
let marker = <Box w-34 h-34 rounded-full fill="green3" position={[position_x,0pt]} x_align={Align.Center} y_align={Align.Center}/>
track
marker
animate(position_x, curve=route)
```

Cambia l'interpolazione del primo keyframe in `"hold"`. Il punto rimane nella sua prima posizione fino al keyframe successivo. `"linear"` si sposta a velocità costante, mentre `"bezier"` applica una transizione morbida attraverso i keyframe.

## Valori con keyframe

Una `Curve<T>` associa il tempo a uno scalare numerico o a una lista numerica di dimensione fissa.

```ebi-signature
curve.sample(time: Duration): T
curve.at(progress: Number): T
curve.duration(): Duration
```

`sample` utilizza un timestamp esatto; `at` utilizza un avanzamento normalizzato in 0..1.
I valori al di fuori dell'intervallo dei keyframe mantengono l'estremo più vicino. I tempi negativi generano un errore.

`animate` accetta `to=` con una durata oppure `curve=`. Con una curva,
la durata predefinita corrisponde al suo ultimo timestamp; una durata esplicita la ridimensiona nel tempo.
`ease` non può essere combinato con `curve`.

## Argomenti di Keyframe

`Keyframe(time: Duration, value: T, ...)` restituisce un record usato in
`Curve(keys=[...])`. Tutti i keyframe devono avere unità di misura e lunghezze di lista corrispondenti.

| Argomento | Tipo / valore predefinito | Significato |
| --- | --- | --- |
| `time` | `Duration`; obbligatorio | Timestamp; il primo keyframe è zero, i tempi successivi crescono in modo stretto. |
| `value` | Scalare numerico o lista numerica di dimensione fissa; obbligatorio | Valore in corrispondenza del keyframe. |
| `interpolation` | `"bezier"` (predefinito), `"linear"`, `"hold"` | Modalità con cui questo keyframe si collega al successivo. |
| `tangents` | `"auto_clamped"` (predefinito), `"auto"`, `"manual"` | Maniglie automatiche con/senza limitazione dell'overshoot, oppure maniglie manuali. |
| `handle_in` / `handle_out` | Opzionale `{time: Duration, value: T}` | Scostamenti rispetto a questo keyframe; il tempo in ingresso è non positivo, quello in uscita è non negativo. |

Rifletti la lista dei keyframe per modificarla in Shrimply. Le curve consentono da 2 a 4096 keyframe, fino a
256 canali e 65.536 componenti keyframe/canale; la durata finita è al massimo di due
ore. Le maniglie devono rimanere ordinate all'interno di ciascun segmento.

## Percorsi geometrici

`Curve(points=[[0,0], [10,20], [30,20]])` definisce un percorso senza orologio.
`at(progress)` campiona la distanza lungo il percorso; `direction(progress)` ne restituisce la
tangente. Anima un valore scalare di avanzamento per controllare la velocità di percorrenza. `sample`
temporizzato, `duration` e `animate(curve=...)` richiedono dei keyframe.

Passa un percorso 2D come destinazione di `move_to`. Il primo e l'ultimo punto impostano le
posizioni iniziale e finale dell'elemento. Usa due coordinate `pt` o due percentuali
in ogni punto, mantenendo le stesse unità ovunque.

```ebi
let arc = Curve(points=[[-120pt, 80pt], [0pt, -75pt], [120pt, 80pt]])
marker.move_to(arc, duration=800ms)
```

I percorsi geometrici usano per impostazione predefinita una temporizzazione lineare e accettano `ease=`. I percorsi con keyframe
usano i propri timestamp e le maniglie di easing. Imposta `duration=` per ridimensionarli nel tempo.
