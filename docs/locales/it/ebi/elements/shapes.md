# Forme e icone

Usa `Path` per disegnare linee, archi, cerchi e forme chiuse. Ogni segmento inizia dal punto finale precedente. Una linea indica il proprio punto finale con `to`. Un arco indica il proprio `center` e `sweep`. La distanza dal punto corrente al centro imposta il raggio. Gli angoli positivi procedono in senso orario, quelli negativi in senso antiorario e 360 gradi formano un cerchio completo.

```ebi-demo-open
Path(start = [-52pt, -24pt], segments = [
    {to = [0pt, -24pt]},
    {center = [0pt, 0pt], sweep = 90deg},
    {to = [24pt, 32pt]},
], width = 6pt, cap = "round", fill = Color("blue2"))

Path(position = [95pt, 0pt], start = [24pt, 0pt],
    segments = [{center = [0pt, 0pt], sweep = 360deg}],
    closed = true, fill = Color("purple3"))
```

Un tracciato aperto usa per impostazione predefinita una traccia da 1pt. Imposta `width` per modificarla. Un tracciato chiuso unisce il primo e l’ultimo punto e riempie l’area racchiusa, a meno che tu non imposti una larghezza di traccia. `cap` accetta `"butt"` (predefinito), `"round"` o `"square"`. `join` accetta `"round"` (predefinito), `"bevel"` o `"miter"`.

Usa [colori e gradienti](../types/colors.md) per il riempimento e i [metodi di animazione](../animation.md#animation-methods) per spostare o rivelare i tracciati. Usa `Box` per gli elementi rettangolari che necessitano anche di layout o angoli arrotondati.

## Icone

Usa `Icon` per disegnare da un set di icone incluso. Usa `fill` o le utility per i gradienti per colorare la grafica, incluse le sue tracce. Le icone sono tracciati vettoriali e si scalano insieme alla scena.

```ebi-demo-open
<Box w-240 h-100 rounded-xl bg-dark4 flex-row items-center justify-center gap-20
    x_align={Align.Center} y_align={Align.Center}>
    <Icon name="document-open-symbolic" set="adw" w-40 fill="blue2"/>
    <Icon name="mail" set="fluent" variant="filled" w-40 fill="light1"/>
    <Icon name="star" set="material" variant="rounded" w-52 h-40
        bg-linear-to-br from-yellow1 to-orange3/>
</Box>
```

| `set` | Grafica | `variant` |
| --- | --- | --- |
| `adw` (predefinito) | Adwaita e GNOME Icon Development Kit | `symbolic` |
| `fluent` | Microsoft Fluent UI System Icons | `regular` (predefinito), `filled`, `light` |
| `material` | Google Material Symbols | `outlined` (predefinito), `rounded`, `sharp`, `outlined-filled`, `rounded-filled`, `sharp-filled` |

I nomi Adwaita accettano il suffisso opzionale `-symbolic`. Fluent e Material usano nomi come `mail`, `arrow_left` e `calendar_month`. La disponibilità varia in base all’icona e alla variante. L’API supporta grafiche basate su tracciati e segnala un errore per le icone che richiedono immagini incorporate o effetti SVG.

Per impostazione predefinita, un’icona mantiene la propria dimensione sorgente. Imposta `width` o `height` per ridimensionarla proporzionalmente. Se vengono impostate entrambe, la grafica viene centrata all’interno del riquadro mantenendo le proporzioni. Le icone accettano le consuete proprietà di layout e animazione degli elementi, incluse opacità, rotazione e scala. Puoi anche chiamare `Icon("search", set = "material", width = 24pt, fill = Color("blue2"))`.
