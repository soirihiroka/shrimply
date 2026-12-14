# Kurven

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

Ändere die Interpolation des ersten Keyframes auf `"hold"`. Der Punkt bleibt
bis zum nächsten Keyframe an seiner ersten Position. `"linear"` bewegt sich mit
gleichmäßiger Geschwindigkeit, während `"bezier"` weich durch die Keyframes
interpoliert.

## Keyframe-Werte

Eine `Curve<T>` bildet Zeit auf einen numerischen Skalar oder eine numerische
Liste fester Größe ab.

```ebi-signature
curve.sample(time: Duration): T
curve.at(progress: Number): T
curve.duration(): Duration
```

`sample` verwendet einen exakten Zeitstempel; `at` verwendet einen normierten
Fortschritt von 0..1. Werte außerhalb des Keyframe-Intervalls halten den
nächstgelegenen Endpunkt. Negative Zeiten schlagen fehl.

`animate` nimmt entweder `to=` mit einer Dauer oder `curve=`. Bei einer Kurve
entspricht die Dauer standardmäßig ihrem letzten Zeitstempel; eine explizite
Dauer skaliert sie zeitlich um. `ease` kann nicht mit `curve` kombiniert werden.

## Keyframe-Argumente

`Keyframe(time: Duration, value: T, ...)` gibt einen Record zurück, der in
`Curve(keys=[...])` verwendet wird. Alle Keyframes müssen übereinstimmende
Einheiten und Listenlängen haben.

| Argument | Typ / Standard | Bedeutung |
| --- | --- | --- |
| `time` | `Duration`; erforderlich | Zeitstempel; der erste Keyframe liegt bei null, nachfolgende Zeiten steigen streng monoton. |
| `value` | Numerischer Skalar oder numerische Liste fester Größe; erforderlich | Wert am Keyframe. |
| `interpolation` | `"bezier"` (Standard), `"linear"`, `"hold"` | Wie dieser Keyframe mit dem nächsten verbunden wird. |
| `tangents` | `"auto_clamped"` (Standard), `"auto"`, `"manual"` | Automatische Tangenten mit/ohne Überschwingungsbegrenzung oder manuelle Tangenten. |
| `handle_in` / `handle_out` | Optional `{time: Duration, value: T}` | Versätze relativ zu diesem Keyframe; eingehende Zeit ist nichtpositiv, ausgehende nichtnegativ. |

Reflektiere die Keyframe-Liste, um sie in Shrimply zu bearbeiten. Kurven
erlauben 2–4096 Keyframes, bis zu 256 Kanäle und 65.536 Keyframe-/Kanalkomponenten;
die endliche Dauer beträgt höchstens zwei Stunden. Tangenten müssen innerhalb
jedes Segments geordnet bleiben.

## Geometrische Pfade

`Curve(points=[[0,0], [10,20], [30,20]])` definiert einen Pfad ohne Uhr.
`at(progress)` tastet die Strecke entlang des Pfads ab; `direction(progress)`
gibt seine Tangente zurück. Animiere einen skalaren Fortschrittswert, um die
Bewegungsgeschwindigkeit zu steuern. Zeitbasierte `sample`, `duration` und
`animate(curve=...)` erfordern Keyframes.

Übergib einen 2D-Pfad als Ziel von `move_to`. Sein erster und letzter Punkt
legen Start- und Endposition des Elements fest. Verwende an jedem Punkt zwei
`pt`-Koordinaten oder zwei Prozentwerte, durchgehend mit denselben Einheiten.

```ebi
let arc = Curve(points=[[-120pt, 80pt], [0pt, -75pt], [120pt, 80pt]])
marker.move_to(arc, duration=800ms)
```

Geometrische Pfade verwenden standardmäßig lineares Timing und akzeptieren
`ease=`. Pfade mit Keyframes verwenden ihre Zeitstempel und Easing-Tangenten.
Setze `duration=`, um sie zeitlich neu zu skalieren.
