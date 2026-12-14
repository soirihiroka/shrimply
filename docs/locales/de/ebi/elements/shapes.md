# Formen und Icons

Verwende `Path`, um Linien, Bögen, Kreise und geschlossene Formen zu zeichnen. Jedes Segment beginnt am vorherigen Endpunkt. Eine Linie benennt ihren Endpunkt mit `to`. Ein Bogen benennt `center` und `sweep`. Der Abstand vom aktuellen Punkt zum Mittelpunkt bestimmt den Radius. Positive Winkel verlaufen im Uhrzeigersinn, negative Winkel gegen den Uhrzeigersinn, und 360 Grad ergeben einen Vollkreis.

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

Ein offener Pfad verwendet standardmäßig eine Konturstärke von 1pt. Setze `width`, um sie zu ändern. Ein geschlossener Pfad verbindet seinen ersten und letzten Punkt und füllt die umschlossene Fläche, sofern du keine Konturstärke angibst. `cap` akzeptiert `"butt"` (Standard), `"round"` oder `"square"`. `join` akzeptiert `"round"` (Standard), `"bevel"` oder `"miter"`.

Verwende [Farben und Verläufe](../types/colors.md) für die Füllung und [Animationsmethoden](../animation.md#animation-methods), um Pfade zu bewegen oder einzublenden. Verwende `Box` für rechteckige Elemente, die ebenfalls Layout-Optionen oder abgerundete Ecken benötigen.

## Icons

Verwende `Icon`, um aus einem mitgelieferten Icon-Set zu zeichnen. Verwende `fill` oder Verlaufsfunktionen, um die Grafik einschließlich ihrer Konturen einzufärben. Icons sind Vektorpfade und skalieren mit der Szene.

```ebi-demo-open
<Box w-240 h-100 rounded-xl bg-dark4 flex-row items-center justify-center gap-20
    x_align={Align.Center} y_align={Align.Center}>
    <Icon name="document-open-symbolic" set="adw" w-40 fill="blue2"/>
    <Icon name="mail" set="fluent" variant="filled" w-40 fill="light1"/>
    <Icon name="star" set="material" variant="rounded" w-52 h-40
        bg-linear-to-br from-yellow1 to-orange3/>
</Box>
```

| `set` | Grafiksammlung | `variant` |
| --- | --- | --- |
| `adw` (Standard) | Adwaita und das GNOME Icon Development Kit | `symbolic` |
| `fluent` | Microsoft Fluent UI System Icons | `regular` (Standard), `filled`, `light` |
| `material` | Google Material Symbols | `outlined` (Standard), `rounded`, `sharp`, `outlined-filled`, `rounded-filled`, `sharp-filled` |

Adwaita-Namen akzeptieren das optionale Suffix `-symbolic`. Fluent und Material verwenden Namen wie `mail`, `arrow_left` und `calendar_month`. Die Verfügbarkeit variiert je nach Icon und Variante. Die API unterstützt pfadbasierte Grafiken und meldet einen Fehler bei Icons, die eingebettete Bilder oder SVG-Effekte erfordern.

Ein Icon verwendet standardmäßig seine Quellgröße. Setze `width` oder `height`, um es proportional zu skalieren. Wenn beides gesetzt ist, wird die Grafik innerhalb des Rahmens zentriert und behält ihr Seitenverhältnis bei. Icons akzeptieren die üblichen Layout- und Animationseigenschaften für Elemente, einschließlich Deckkraft, Rotation und Skalierung. Du kannst auch `Icon("search", set = "material", width = 24pt, fill = Color("blue2"))` aufrufen.
