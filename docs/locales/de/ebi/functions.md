# Funktionen

Gib einer Funktion typisierte Parameter und einen Rückgabetyp und rufe sie anschließend über ihren Namen oder mit der [XML-Tag-Syntax](syntax.md#xml-tag-syntax) auf.

```ebi-demo
fn double(value: Number): Number { return value * 2 }
double(21)
```

Generische Funktionen unterstützen Standardwerte für Typparameter (`<T = Data>`) und Einschränkungen (`<T: Numeric>`). Übergib Typargumente in der Reihenfolge ihrer Deklaration oder benenne sie explizit, wie in `choose<Right = String>(...)`. Positionale Argumente stehen vor benannten Argumenten. Ein ausgelassenes Typargument kann dennoch abgeleitet werden oder seinen deklarierten Standardwert verwenden. Auch generische Typaliase akzeptieren benannte Argumente.

## Reine Funktionen und Fähigkeiten

Funktionen sind standardmäßig rein: Sie können ihre Argumente, unveränderliche äußere `let`-Werte sowie reine Hilfsfunktionen lesen und lokale Hilfsvariablen verändern. Das Lesen oder Schreiben von äußerem Zustand, das Entgegennehmen von Live-Signalen oder das Durchführen externer Lesezugriffe erfordert explizite Fähigkeiten in der Deklaration:

```ebi
let offset = 2
fn double(value: Number): Number { return value * 2 + offset }

mut count = 0
fn<ref> current_count(): Number { return count }
fn<mut, ref> increment(): Unit { count = count + 1 }
fn introduction(): Animation { return wait(2s) }
```

- `mut` erlaubt veränderliche Parameter und beobachtbare Schreibzugriffe.
- `sig` erlaubt Live-Signalparameter und Signal-Rückgabewerte.
- `ref` erlaubt das Lesen von äußerem veränderlichem oder Signal-Zustand sowie von externen Ressourcen.

Fähigkeiten sind Teil des Typs einer Funktion (wie `fn (value: Number): Number` oder `fn<ref> (): Number`), und ein Aufrufer muss jede Fähigkeit erlauben, die von seinen aufgerufenen Funktionen benötigt wird. Boolesche `assert(condition, message=...)`-Aufrufe und schreibgeschützte Datenabfragen sind rein.

## Signalparameter und Rückgabewerte

Ein regulärer Parameter tastet den aktuellen Wert zum Zeitpunkt des Aufrufs ab. Markiere einen Parameter und Rückgabetyp mit `sig` (und gib der Funktion die Fähigkeit `<sig>`), um Werte live zu halten:

```ebi
fn<sig> twice(sig value: Number): sig Number {
    return value * 2
}

mut count = 1
sig doubled = twice(count)
let saved = doubled
count = 2
assert(doubled == 4)
assert(saved == 2)
```

Ein `sig`-Parameter akzeptiert auch Konstanten. Schreibe `: sig List<Number>`, um eine Live-Liste zurückzugeben.

## Anonyme Funktionen

Anonyme Funktionen verwenden dieselbe Syntax für typisierte Parameter und Rückgabewerte und erfassen lexikalische Bindungen:

```ebi-demo
let double = fn (value: Number): Number { return value * 2 }
let answers = [1, 2, 3].map(fn (value: Number): Number {
    return double(value)
})
answers
```

## Partielle Anwendung

Übergib einer Funktion mit einer einzigen Klausel ein oder mehrere benannte Argumente, während mindestens ein erforderliches Argument offen bleibt, um eine neue Funktion für die verbleibenden Parameter zu erstellen. Ebi prüft die Typen der gebundenen Argumente sofort. Sobald alle erforderlichen Argumente übergeben sind, ruft Ebi die Funktion auf und füllt alle ausgelassenen optionalen Parameter mit ihren Standardwerten auf.

```ebi-demo
fn shift(value: Number, offset: Number): Number {
    return value + offset
}

let plus_two = shift(offset = 2)
let operations = { shift = plus_two }
let values = [1, 2, 3].map(operations.shift)
values
```

Gewöhnliche gebundene Argumente werden beim Erstellen der partiellen Funktion abgetastet, während gebundene `sig`-Parameter live bleiben. Partielle Funktionen können als Argumente übergeben, zurückgegeben, in Datensätzen oder Listen gespeichert oder an [GPU-Funktionen](#gpu-functions) übergeben werden.

## Abgesicherte Funktionsklauseln

Eine Funktion kann mehrere disjunkte Klauseln deklarieren, die über String-Literale oder numerische Einschränkungen ausgewählt werden:

```ebi-demo
fn delay(time: "1s"): Duration { return 1s }
fn delay(time: "2s"): Duration { return 2s }

fn repetitions(count: Int < 1): Duration { return 0s }
fn repetitions(count: Int >= 1): Duration { return count * 1s }

delay("1s") + repetitions(3)
```

`Int` ist eine ganzzahlige Einschränkung von `Number`. Vergleiche erfordern zueinander passende Einheiten (wie `Duration <= 1s`). Die Definitionsbereiche der Klauseln müssen nachweislich disjunkt sein – überlappende Klauseln führen zu einem Kompilierfehler, anstatt über die Reihenfolge im Quelltext aufgelöst zu werden.

## Funktionsdokumentation

Setze aufeinanderfolgende Kommentarzeilen mit `#` oder `##` direkt über eine Funktionsdeklaration, um sie zu dokumentieren. Der Language Server stellt die Markdown-Zusammenfassung in Hover-Hinweisen, der Autovervollständigung und der Signaturhilfe dar. Verwende `@param` für Parameter, `@returns` für das Ergebnis und `@example` für Beispiele:

```ebi
## Offset a position by the scene margin.
## @param position - The original horizontal position.
## @returns The position with the margin added.
fn inset(position: Length): Length { return position + 8pt }
```

Schreibe separate Dokumentationskommentare über Überladungsklauseln, um jede Klausel zu beschreiben.

## GPU-Funktionen

Eine Ebi-Funktion, die `ctx: ShaderContext` entgegennimmt und ein `Color` zurückgibt, kann über `ShaderTexture` oder `Material.shader` pro Texel auf der GPU ausgeführt werden. Verwende [partielle Anwendung](#partial-application), um Uniforms und Live-`sig`-Parameter namentlich zu binden:

```ebi-demo-open
fn<sig> rings(ctx: ShaderContext, sig phase: Number, shadow: Color, tint: Color): Color {
    let x = ctx.aspect * (2 * ctx.u - 1) - 0.26 * cos(phase)
    let y = 2 * ctx.v - 1 - 0.26 * sin(phase)
    let distance = hypot(x, y)
    let wave = 0.5 + 0.5 * cos(20 * distance - 3 * phase)
    let glow = wave * wave / (1 + 1.15 * distance * distance)
    return Rgb(
        lerp(shadow.to_rgb().red, tint.to_rgb().red, glow),
        lerp(shadow.to_rgb().green, tint.to_rgb().green, glow),
        lerp(shadow.to_rgb().blue, tint.to_rgb().blue, glow),
    )
}

fn<sig> plasma(ctx: ShaderContext, sig phase: Number): Color {
    let x = ctx.aspect * (2 * ctx.u - 1)
    let y = 2 * ctx.v - 1
    let flow_x = x + 0.38 * sin(2 * y + 0.95 * cos(3 * x + phase))
    let flow_y = y + 0.33 * cos(2.4 * x - 0.95 * sin(3 * y - phase))
    let current = sin(3.8 * flow_x + 2.6 * flow_y + 1.4 * sin(2.7 * flow_y - phase))
    let shear = cos(1.7 * flow_x - 4.6 * flow_y + 1.2 * sin(2.1 * flow_x + phase))
    let seam = sin(4.5 * flow_y + 2.4 * flow_x + 1.6 * current)
    let glow = 0.5 + 0.24 * current + 0.18 * shear + 0.08 * seam
    let rim = 1 - abs(seam)
    let hue = TAU * (0.56 + 0.89 * glow - 0.21 * shear)
    let highlight = glow * glow * (0.6 * glow + 0.18 * rim * rim)
    let chroma = 0.5 * glow * (1 - highlight)
    return Rgb(
        highlight + chroma * (1 + cos(hue)),
        highlight + chroma * (1 + cos(hue - TAU / 3)),
        highlight + chroma * (1 + cos(hue + TAU / 3)),
    )
}

mut progress = 0
sig phase = TAU * progress
let ripple_shader = rings(phase = phase, shadow = Color("dark4"), tint = Color("blue1"))
let plasma_shader = plasma(phase = phase)

<Box w-full h-full p-14 gap-10 flex-row fill="#11141D">
    <Box flex-1 h-full p-8 rounded-lg fill="#202638">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader = ripple_shader)}/>
    </Box>
    <Box flex-1 h-full p-8 rounded-lg fill="#302331">
        <Image width={100%} height={100%} rounded src={ShaderTexture(shader = plasma_shader)}/>
    </Box>
</Box>
animate(progress, to = 1, duration = 6s, ease = "linear")
```

### `ShaderContext` und unterstützte Teilmenge

- `ctx.u`, `ctx.v` und `ctx.uv` liefern normalisierte Koordinaten ausgehend von der oberen linken Ecke.
- `ctx.resolution` gibt die Texturgröße in Pixeln an, `ctx.aspect` ist die Breite geteilt durch die Höhe und `ctx.dpi` gibt die DPI des Viewports an.
- Gebundene Argumente bleiben typgeprüft; gebundene `sig`-Parameter werden in jedem Frame abgetastet und aktualisieren die GPU-Textur automatisch.
- Lasse `size` bei `ShaderTexture` weg, um die Pixelabmessungen des `Image`-Frames zu übernehmen, oder übergib `size` für eine [Textur](types/textures.md) mit fester Auflösung.
- Unterstützte gebundene Eingabetypen: einheitenlose `Number`, `Bool`, `Color` und numerische Listen fester Größe.
- Unterstützte Konstrukte im Funktionsrumpf: Arithmetik, Vergleiche, `let`, `if`, `return`, konstante Listenindizierung, `Rgb`, literale `Color`-Werte, Lesezugriffe auf RGB-Kanäle, unterstützte mathematische Funktionen sowie direkte Aufrufe reiner Hilfsfunktionen. Die GPU-Auswertung verwendet 32-Bit-Gleitkommazahlen; gib normalisierte, endliche Farbkanäle zurück.

### Mathematik auf CPU und GPU

Gewöhnlicher Ebi-Code sowie Textur-, Material-, Vertex- und Fragment-Shader teilen sich Skalar- und Vektoroperationen. Zu den Skalaroperationen gehören `fract`, `lerp`, `smoothstep`, `clamp` und Trigonometrie. Zu den Vektoroperationen gehören `dot`, `norm`, `normalize` und `cross`. Verwende Listen fester Länge mit zwei bis vier Zahlen für Shader-Vektoren und drei Zahlen für `cross`. Das Normalisieren eines Nullvektors gibt null zurück.

Beide Gradienten-Rauschfunktionen nehmen eine zweielementige `List<Number, 2>` entgegen und geben `[value, dx, dy]` zurück, wobei `dx` und `dy` die analytischen partiellen Ableitungen nach den Eingabekoordinaten sind. Du kannst sie sowohl in gewöhnlichem Ebi-Code als auch in Mesh-Vertex- und Fragment-Shadern verwenden.

| Funktion | Gitter und Interpolation |
| --- | --- |
| `perlin_noise([x, y])` | Verbessertes Perlin-Rauschen mit quintischer Interpolation auf einem Quadratgitter. |
| `simplex_noise([x, y])` | Simplex-Gradientenrauschen mit radialem Abfall auf einem Dreiecksgitter. |

### WGSL exportieren

`shader_wgsl(shader = ripple_shader)` gibt den generierten WGSL-Compute-Quelltext zurück, ohne einen GPU-Pass auszuführen. Ein WebGPU-Host bindet eine RGBA8-Speichertextur an Gruppe 0, Binding 0 und führt den Dispatch in 8×8-Workgroups aus. Binding 1 ist ein schreibgeschützter, gepackter 32-Bit-Float-Puffer, der mit der DPI beginnt, gefolgt von den gebundenen Argumenten an den im generierten Quelltext benannten Offsets (`Bool` verwendet 0/1; `Color` verwendet direkte sRGBA-Kanäle).
