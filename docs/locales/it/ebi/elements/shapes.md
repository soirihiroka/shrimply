# Forme e icone

## Tracciati vettoriali

Usa `Path` per disegnare polilinee, archi circolari e forme vettoriali chiuse. Ogni segmento inizia dove è terminato il segmento precedente: `{to = [x, y]}` traccia una linea retta e `{center = [cx, cy], sweep = angle}` descrive un arco attorno a `center` (gli angoli positivi procedono in senso orario; `360deg` disegna un cerchio completo).

```ebi-demo-open
mut head = 0.25

Path(start=[-110pt, -24pt], segments=[
    {to=[-58pt, -24pt]},
    {center=[-58pt, 0pt], sweep=90deg},
    {to=[-34pt, 32pt]},
], width=6pt, cap="round", fill=Color("blue2"))

Path(position=[18pt, 0pt], start=[26pt, 0pt],
    segments=[{center=[0pt, 0pt], sweep=360deg}],
    closed=true, fill=Color("purple3"))

Path(position=[102pt, 0pt], start=[28pt, 0pt],
    segments=[{center=[0pt, 0pt], sweep=360deg}],
    closed=true, width=5pt, cap="round", progress=head, span=0.35, fill=Color("orange3"))

animate(head, to=1, duration=1.8s, ease="linear")
```

- I tracciati aperti usano per impostazione predefinita un tratto di `1pt` (`width=1pt`). I tracciati chiusi (`closed=true`) ricollegano il punto finale a `start` e riempiono l'interno, a meno che non imposti esplicitamente uno spessore di tratto `width`.
- `cap` accetta `"butt"` (predefinito), `"round"` o `"square"`; `join` accetta `"round"` (predefinito), `"bevel"` o `"miter"`.
- Su qualsiasi `Path` con tratto, `progress` (`0..1`, predefinito `1`) posiziona la punta avanzata come frazione della lunghezza del tracciato e `span` (`0..1`, predefinito `1`) limita la scia visibile dietro di essa.
- Stilizza i tracciati con [colori o gradienti lineari](../graphics.md) e animali con i [metodi di animazione](../animation.md#animation-methods) come `create()`, `write()` e `transform_to(...)`. Per deformare griglie di coordinate e polilinee tramite una funzione di mappatura 2D, consulta [Griglie e tracciati deformabili](../charts/functions-and-data.md#deformable-grids-and-paths).

## Scie di movimento

`TracedPath(marker, window=850ms)` disegna una scia navigabile che segue l'ultima finestra `window` di `marker.position` (predefinito `1s`). Monta `marker` dopo la scia per disegnarlo sopra:

```ebi-scene
../scenes/traced_path.ebi
```

- Centra il marcatore (`x_align={Align.Center}`, `y_align={Align.Center}`), usa coordinate in punti per `position` e posiziona entrambi gli elementi al livello superiore oppure dentro un unico `Box` a dimensione fissa con `absolute` sul marcatore (mantieni entrambi fuori dagli elenchi `sig` reattivi).
- Aumenta `samples` (predefinito `64`) per curve più strette e personalizza il tratto con `width`, `fill`, `opacity`, `cap` e `join`.

## Icone

Usa `Icon` per renderizzare grafica vettoriale scalabile dai cataloghi di icone inclusi in Ebi, colorata con `fill` o con le [utilità di gradiente](../graphics.md#linear-gradients):

```ebi-demo-open
<Box w-240 h-100 rounded-xl bg-dark4 flex-row items-center justify-center gap-20
    x_align={Align.Center} y_align={Align.Center}>
    <Icon name="document-open-symbolic" set="adw" w-40 fill="blue2"/>
    <Icon name="mail" set="fluent" variant="filled" w-40 fill="light1"/>
    <Icon name="star" set="material" variant="rounded" w-52 h-40
        bg-linear-to-br from-yellow1 to-orange3/>
</Box>
```

| `set` | Catalogo | `variant` |
| --- | --- | --- |
| `"adw"` (predefinito) | Adwaita e GNOME Icon Development Kit | `"symbolic"` (suffisso `-symbolic` facoltativo in `name`) |
| `"fluent"` | Microsoft Fluent UI System Icons | `"regular"` (predefinito), `"filled"`, `"light"` |
| `"material"` | Google Material Symbols | `"outlined"` (predefinito), `"rounded"`, `"sharp"`, `"outlined-filled"`, `"rounded-filled"`, `"sharp-filled"` |

Imposta una sola dimensione (`width` o `height`) per scalare proporzionalmente, oppure entrambe per centrare l'icona in quel riquadro preservando le proporzioni. Puoi anche chiamare `Icon("search", set="material", width=24pt, fill=Color("blue2"))`.
