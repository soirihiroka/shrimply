# Formen und Icons

## Vektorpfade

Verwende `Path`, um Polylinien, Kreisbögen und geschlossene Vektorformen zu zeichnen. Jedes Segment beginnt dort, wo das vorherige Segment endete: `{to = [x, y]}` zeichnet eine gerade Linie, und `{center = [cx, cy], sweep = angle}` zieht einen Bogen um `center` (positive Winkel verlaufen im Uhrzeigersinn; `360deg` zeichnet einen Vollkreis).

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

- Offene Pfade verwenden standardmäßig eine `1pt`-Kontur (`width=1pt`). Geschlossene Pfade (`closed=true`) verbinden den letzten Punkt wieder mit `start` und füllen ihr Inneres, sofern keine explizite Konturstärke `width` gesetzt wird.
- `cap` akzeptiert `"butt"` (Standard), `"round"` oder `"square"`; `join` akzeptiert `"round"` (Standard), `"bevel"` oder `"miter"`.
- Bei jedem konturierten `Path` positioniert `progress` (`0..1`, Standard `1`) die vordere Spitze als Anteil der Pfadlänge, und `span` (`0..1`, Standard `1`) begrenzt die sichtbare Spur dahinter.
- Gestalte Pfade mit [Farben oder linearen Verläufen](../graphics.md) und animiere sie mit [Animationsmethoden](../animation.md#animation-methods) wie `create()`, `write()` und `transform_to(...)`. Um Koordinatengitter und Polylinien mit einer 2D-Abbildungsfunktion zu verzerren, siehe [Verformbare Gitter und Pfade](../charts/functions-and-data.md#deformable-grids-and-paths).

## Bewegungsspuren

`TracedPath(marker, window=850ms)` zeichnet eine direkt ansteuerbare Spur, die dem letzten Zeitraum `window` von `marker.position` folgt (Standard `1s`). Binde `marker` nach der Spur ein, damit er darüber gezeichnet wird:

```ebi-scene
../scenes/traced_path.ebi
```

- Zentriere den Marker (`x_align={Align.Center}`, `y_align={Align.Center}`), verwende Punktkoordinaten für `position` und platziere beide Elemente auf oberster Ebene oder gemeinsam in einer `Box` fester Größe mit `absolute` auf dem Marker (halte beide außerhalb reaktiver `sig`-Listen).
- Erhöhe `samples` (Standard `64`) für engere Kurven und gestalte die Kontur mit `width`, `fill`, `opacity`, `cap` und `join`.

## Icons

Verwende `Icon`, um skalierbare Vektorgrafiken aus Ebis mitgelieferten Icon-Katalogen darzustellen, eingefärbt mit `fill` oder [Verlaufs-Utilities](../graphics.md#linear-gradients):

```ebi-demo-open
<Box w-240 h-100 rounded-xl bg-dark4 flex-row items-center justify-center gap-20
    x_align={Align.Center} y_align={Align.Center}>
    <Icon name="document-open-symbolic" set="adw" w-40 fill="blue2"/>
    <Icon name="mail" set="fluent" variant="filled" w-40 fill="light1"/>
    <Icon name="star" set="material" variant="rounded" w-52 h-40
        bg-linear-to-br from-yellow1 to-orange3/>
</Box>
```

| `set` | Katalog | `variant` |
| --- | --- | --- |
| `"adw"` (Standard) | Adwaita und GNOME Icon Development Kit | `"symbolic"` (optionales Suffix `-symbolic` bei `name`) |
| `"fluent"` | Microsoft Fluent UI System Icons | `"regular"` (Standard), `"filled"`, `"light"` |
| `"material"` | Google Material Symbols | `"outlined"` (Standard), `"rounded"`, `"sharp"`, `"outlined-filled"`, `"rounded-filled"`, `"sharp-filled"` |

Setze eine Dimension (`width` oder `height`), um proportional zu skalieren, oder beide, um das Icon unter Beibehaltung des Seitenverhältnisses in diesem Rahmen zu zentrieren. Du kannst auch `Icon("search", set="material", width=24pt, fill=Color("blue2"))` aufrufen.
