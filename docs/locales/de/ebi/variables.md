# Variablen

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


## Bindungen und Reaktivität

Ebi bietet drei Bindungsformen:

- `let` erfasst einen unveränderlichen Schnappschuss eines Werts zum aktuellen
  Zeitpunkt.
- `mut` erstellt eine veränderliche Eingabe, die du neu zuweisen oder mit
  `animate(...)` steuern kannst.
- `sig` definiert ein reaktives Signal, das aus anderen Eingaben abgeleitet wird
  und sich automatisch aktualisiert, sobald sich diese Eingaben ändern.

Standardnamen sind geschützt, und das Überdecken (Shadowing) einer
umschließenden Bindung ist ein Fehler.

Elementattribute behalten Live-Ausdrücke bei. Verwende `let saved = level`,
wenn du einen Schnappschuss statt einer Live-Abhängigkeit benötigst.
Signalausdrücke müssen rein (pure) sein, und zwei Animationen können nicht
gleichzeitig auf dieselbe `mut`-Eingabe schreiben.

Informationen zum Übergeben und Zurückgeben von Live-Signalen in Funktionen
findest du unter [Signalparameter und -rückgabewerte](functions.md#signal-parameters-and-returns).
Informationen zur Keyframe-Animation von Signalen findest du unter
[Kurven](types/curves.md).

## Reflektierte Eingaben

`reflect(default, key=..., label=...)` stellt eine typisierte Laufzeiteingabe
auf Modulebene bereit, sodass Werte im Inspektor von Shrimply, im
Browser-Playground oder in der [CLI](cli.md#reflected-input-overrides) angepasst
werden können:

```ebi-demo
let title = reflect("Opening titles")
let accent = reflect(Color("blue3"), key="palette.accent", label="Accent Color")
let max_lines: Option<Number> = reflect(None)
let opacity: Percent<0%, 100%, 5%> = reflect(50%)
let style = { fill=reflect(Color("light1")), radius=reflect(12pt) }
{title=title, colors=[accent, style.fill], max_lines=max_lines, opacity=opacity, style=style}
```


### Begrenzte Zahlen- und Einheitentypen

`Percent<0%, 100%, 5%>` deklariert in dieser Reihenfolge ein inklusives Minimum,
ein inklusives Maximum und die Schrittweite der Inspektorsteuerung. Alle drei
Argumente verwenden die Einheit des Basistyps – zum Beispiel
`Number<0.25, 3, 0.05>` für die Wiedergabegeschwindigkeit oder
`Duration<0s, 2s, 50ms>` für eine Verzögerung. Ein expliziter Wert wie `53%`
ist innerhalb der Grenzen weiterhin gültig, und Ebi prüft die Grenzen sowohl
für Standardwerte als auch für Überschreibungen.

Benenne ein beliebiges Argument, um es unabhängig festzulegen. Beispielsweise
lässt `Length<step=1pt>` die Länge unbegrenzt und gibt der Inspektorsteuerung
eine Schrittweite von 1 pt. `Length<12pt, step=1pt>` legt zusätzlich ein
Minimum fest. Ausgelassene Grenzen und Schrittweiten verwenden die
Einstellungen des Basistyps.

### Reflexionsregeln

- Standardschlüssel lauten `relative/file.ebi::variable_name` (plus verschachtelte
  Feldpfade wie `style.fill`). Setze einen expliziten `key="..."`, um
  gespeicherte Überschreibungen über Variablenumbenennungen hinweg stabil zu
  halten; doppelte Schlüssel schlagen fehl.
- `reflect` muss einmalig auf Modulebene ausgeführt werden, außerhalb von Hilfsfunktionen, Schleifen und Verzweigungen. In einer `sig`-Deklaration muss es der gesamte Initialisierer sein; lege Berechnungen in ein eigenes Signal.

### Werte zwischen Clips teilen

In Shrimply gibt `let gain = reflect(100)` dem Clip eine bearbeitbare Konstante. Verwende `sig level = reflect(0.25)`, wenn die Eingabe zusätzlich eine Verbindung akzeptieren soll. Der Standardwert liefert den lokalen Wert, bis du ihn überschreibst oder eine Quelle verbindest.

Stelle einem `let` oder `sig` auf oberster Ebene `export` voran, um seinen Wert anderen Clips anzubieten. Diese Szene exportiert zum Beispiel eine sich ändernde Zahl und eine bearbeitbare Farbe.

```ebi
export let accent = reflect(Color("red"))
mut progress = 0
export sig wave = progress * 0.5
<Box w-100 h-100 fill={accent} opacity={wave}/>
animate(progress, to=1, duration=2s)
```

Wähle im Inspektor **Signals** des empfangenden Clips einen kompatiblen Export aus dem Menü **source** der Eingabe aus. Das Menü listet Szenen und [Eigenschafts-Ausdrücke](expressions.md) derselben Sequenz auf und schließt Verbindungen aus, die einen Zyklus erzeugen würden. Shrimply tastet die Quelle zur aktuellen Sequenzzeit mithilfe der eigenen Uhr des Quell-Clips ab. Wähle **Local**, um die Verbindung zu trennen und deinen lokalen Wert wiederherzustellen. Ein fehlender Export erscheint als **Unavailable**, bis du die Verbindung trennst oder einen Ersatz auswählst.
