# Diagramme

Beginne mit `Axes()` für ein Koordinatensystem oder `NumberPlane()` für ein
Raster. Dieselben Koordinaten platzieren Kurven, Markierungen, Hilfslinien und
Beschriftungen. Diese visuellen Elemente sind Ebi-Elemente, die du platzieren
und animieren kannst.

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

Ändere **Amplitude**, um zu sehen, wie sich Kurve und Markierung gemeinsam
bewegen. Sie beziehen ihre Koordinaten aus demselben Signal. Wenn du `Plot`
bewegst, bewegen sich seine Achsen und alle Kindelemente gemeinsam. Jede
Datenreihe lässt sich auch als eigenständiges Element einbinden und animieren.
Ein Plot verwendet den Bereich der x-Achse, sofern du kein separates `x_range`
angibst. Bei Achsen bestimmt ein dritter Bereichswert die Schrittweite der
Teilstriche. Im Abtastbereich eines Plots steuert er die Abtastschrittweite.
Ebi-Längen wie `320pt` legen `x_length` und `y_length` fest.

## Diagramm-Leitfäden

- <span id="plot-functions-data-and-annotations"></span>[Funktionen und Daten](charts/functions-and-data.md) behandelt Achsen, Kurven, Punkte und Anmerkungen.
- <span id="show-a-distribution"></span><span id="choose-a-plot"></span>[Verteilungen](charts/distributions.md) behandelt Histogramme, Dichteschätzungen und statistische Plots.
- <span id="transition-from-a-flat-plot-to-3d"></span><span id="add-a-3d-surface"></span>[3D-Plots](charts/3d-plots.md) behandelt 3D-Trajektorien, Flächen, Strömungsfelder und Vektorfelder.
