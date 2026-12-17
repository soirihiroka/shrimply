# Eigenschafts-Ausdrücke

Verwende die Code-Schaltfläche neben einer Inspektor-Eigenschaft, um sie mit
[Ebi](syntax.md) zu steuern. Der Ausdruck erhält das normale oder per Keyframe
animierte `value` der Eigenschaft und wird zur aktuellen Clip-Zeit ausgewertet;
der letzte Ausdruck liefert den neuen Wert.

```ebi
value + sin(t)
```

Informationen zu KI-Inline-Vervollständigungen beim Bearbeiten von Ausdrücken
auf dem Desktop findest du in der
[GitHub Copilot-Integration](../editor/integrations/copilot.md).

## Ausdrücke schreiben

Verwende `return`, wenn ein Skript verzweigt. Klammern um Bedingungen sind
optional:

```ebi
if t < 1s {
    return value
} else if t < 2s {
    return value * 2
}
value * 3
```

Verwende `condition ? yes : no`, um einen Wert auszuwählen; nur der gewählte
Zweig wird ausgeführt:

```ebi
t < 1 ? 0 : 100
```

Eigenschafts-Ausdrücke unterstützen Mathematik, Listen, typisierte Funktionen, lokale Variablen und [geteilte Werte](variables.md#sharing-values-between-clips). Szenenaufbau, Animationsplanung, Ressourcenzugriffe und Importe erfordern eine [Ebi-Szene](elements.md).

Lege diesen Ausdruck zum Beispiel auf **Position**. Stelle unter **Signals** **Gain** auf die gewünschte Entfernung ein und wähle einen numerischen Export wie `wave` für **Level source**. Mit den lokalen Standardwerten bewegt sich der Clip um 25 Pixel nach rechts. Andere Ausdrücke und Szenen können `offset` als Quelle verwenden.

```ebi
sig level = reflect(0.25)
let gain = reflect(100)
export sig offset = level * gain
value + [offset, 0]
```

Um eine per Keyframe animierte numerische Eigenschaft zu teilen, ohne sie zu verändern, schreibe `export sig amount = value` in die erste Zeile und `value` in die letzte Zeile.

## Eigenschaftswerte

* Zahlen stellen `value` und `x` bereit.
* 2D- und 3D-Vektoren stellen `value` als Zahlenliste fester Größe sowie `x`, `y`
  und (bei 3D) `z` bereit. Gib eine Liste derselben Größe zurück.
* Farben stellen ein `Color` sowie die Kanäle `r`, `g`, `b` und `a` im Bereich
  `0..1` bereit. Gib eine Ebi-Farbe wie `Rgb(r, g, b, alpha=0.5)` oder
  `Hsv(120deg, 0.8, 1)` zurück.
* Wahrheitswerte und Text geben `Bool` und `String` zurück. Bei einer
  diskreten Auswahl gib den entsprechenden Optionsschlüssel als Zeichenkette
  zurück.

Addiere einen Vektor direkt zu einer animierten Position:

```ebi
value + [0, sin(t * 4) * 20]
```

## Projektwerte und Zeit

* `t` ist die Ausdruckszeit des Clips (`time` und `local_t` sind Aliase). Diese
  Werte sowie `duration` verwenden Ebis exakten Typ `Duration`, der bei
  Verwendung als `Number` in Sekunden umgerechnet wird.
* `fps` ist die effektive Bildrate mit dem exakten Typ `Rate`; die
  Multiplikation einer Dauer mit `fps` ergibt eine Frame-Anzahl.
* `canvas_width` und `canvas_height` geben die Abmessungen der Projektleinwand an.
  `media_width` und `media_height` (Aliase `source_width` / `source_height`)
  liefern die Quellabmessungen oder fallen auf die Leinwand zurück.
* `seed` ist eine deterministische Ganzzahl für das aktuelle Element und die
  aktuelle Zeit.

`frame_index(t, fps)` gibt den zugehörigen Frame-Index zurück.
`timecode(frame, fps, drop_frame=false)` formatiert einen nicht-negativen Frame
als SMPTE-Timecode, und `timecode_parts` gibt `{hours, minutes, seconds, frames}`
zurück:

```ebi
timecode(frame_index(t, fps), fps, drop_frame=true)
```

## Mathematik und Audio

`sin`, `cos` und `tan` akzeptieren Bogenmaß oder einen Winkel wie `45deg`.
`lerp(a, b, progress)` interpoliert Zahlen oder passende Zahlenlisten. `trunc`
schneidet den Nachkommateil einer Zahl ab.

`random()` gibt einen deterministischen Zufallswert in `[-1, 1)` zurück.
`shake()` erzeugt weiches Rauschen zur aktuellen Zeit – übergib eine
dimensionslose Phase zur Steuerung der Geschwindigkeit und unterschiedliche
Seeds für unabhängige Achsen:

```ebi
let phase = t * 8
value + [shake(phase, 0), shake(phase, 1)] * 12
```

`vol()` gibt die aktuelle Spitzenamplitude des gesamten Audiomixes in `0..1`
zurück. `vol([0, 2])` wählt nullbasierte Audiospuren aus. `mouth()` und
`mouth([0, 2])` folgen denselben Spurauswahlregeln; siehe
[Lippensynchronisation](lip-sync.md).

## Fehler

Wenn ein Ausdruck leer ist, deaktiviert ist, fehlschlägt oder den falschen Typ
zurückgibt, greift Shrimply auf den normalen oder per Keyframe animierten Wert
der Eigenschaft zurück.
