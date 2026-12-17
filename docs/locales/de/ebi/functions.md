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

Gewöhnliche gebundene Argumente werden beim Erstellen der partiellen Funktion abgetastet, während gebundene `sig`-Parameter live bleiben. Partielle Funktionen können als Argumente übergeben, zurückgegeben, in Datensätzen oder Listen gespeichert oder an [GPU-Shader](graphics/shaders.md) übergeben werden.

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
