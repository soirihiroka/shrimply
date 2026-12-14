# Grafici

Inizia con `Axes()` per un grafico o `NumberPlane()` per una griglia. Le stesse
coordinate posizionano curve, marcatori, guide ed etichette. Questi elementi visivi sono
elementi Ebi che puoi posizionare e animare.

```ebi-demo-open
let ax = NumberPlane(x_range=[-6, 6, 2], y_range=[-2, 2, 1])
let amplitude = reflect(1)
fn wave(x: Number, phase: Number): Number {
    return amplitude * sin(x + phase)
}
mut phase = 0
<Plot axes={ax}>
    {ax.plot(wave, parameter=phase, fill=Color("blue2"))}
    {ax.scatter([[0, wave(0, phase)]], radius=4pt, fill=Color("orange3"))}
</Plot>
animate(phase, to=TAU, duration=3s, ease="linear")
```

Modifica **Amplitude** per vedere la curva e il marcatore muoversi insieme. Essi derivano
le proprie coordinate dallo stesso segnale. Spostando
il `Plot` si spostano insieme i suoi assi e tutti i suoi elementi figli. Ogni serie può
anche essere montata e animata come elemento indipendente. Un grafico utilizza l'intervallo
dell'asse x a meno che non gli venga fornito un `x_range` separato. Per gli assi, un terzo valore di intervallo
rappresenta il passo delle tacche. Nell'intervallo di campionamento di un grafico controlla il passo di campionamento.
Lunghezze Ebi come `320pt` impostano `x_length` e `y_length`.

## Guide ai grafici

- <span id="plot-functions-data-and-annotations"></span>[Funzioni e dati](charts/functions-and-data.md) tratta assi, curve, punti e annotazioni.
- <span id="show-a-distribution"></span><span id="choose-a-plot"></span>[Distribuzioni](charts/distributions.md) tratta istogrammi, stime di densità e grafici statistici.
- <span id="transition-from-a-flat-plot-to-3d"></span><span id="add-a-3d-surface"></span>[Grafici 3D](charts/3d-plots.md) tratta traiettorie 3D, superfici, campi di flusso e campi vettoriali.
