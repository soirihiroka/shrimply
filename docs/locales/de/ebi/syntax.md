# Syntax

## Anweisungen, Blöcke und Kommentare

* Blöcke verwenden geschweifte Klammern `{ ... }`. Einrückung ist rein kosmetisch.
* Beende eine Anweisung mit einem Semikolon oder einem Zeilenumbruch, wenn das nächste Token sie nicht fortsetzen kann. Eine neue Zeile, die mit `(` oder `[` beginnt, setzt einen Aufruf- oder Indexausdruck fort; verwende dort ein Semikolon, um eine eigenständige Anweisung zu beginnen.
* Halte einen Rückgabewert auf derselben Zeile wie `return` oder öffne für einen mehrzeiligen Wert in dieser Zeile eine Klammer. Ein alleinstehendes `return` liefert `Unit`.
* Kommentare beginnen außerhalb von Zeichenketten mit `#` und reichen bis zum Zeilenende (Hex-Farben müssen in Anführungszeichen stehen: `Color("#3584e4")`). Aufeinanderfolgende `#`- oder `##`-Zeilen über einer Funktion werden zur [Funktionsdokumentation](functions.md#function-documentation).
* Benannte Argumente und Record-Werte verwenden `=` (`wait(duration=1s)`, `{ field = value }`). Doppelpunkte deklarieren Typen (`name: Type`) und trennen Dictionary-Einträge (`{"key": value}`).
* In Signaturen kennzeichnet `?` ein optionales Argument (`name?: String`).
* `"home" / "user"` fügt Pfadsegmente nach den Pfadregeln der Host-Plattform zusammen (`"home/user"` unter Unix, `home\user` unter Windows).

## Bedingungen

Verwende `if ready { ... }` oder `if (ready) { ... }` und verkette Zweige mit `else if`. Nutze `ready ? 1 : 0`, um einen Wert auszuwählen; dabei wird nur der ausgewählte Zweig ausgeführt. Verschachtelte Bedingungen wie `a ? 1 : b ? 2 : 3` werden als `a ? 1 : (b ? 2 : 3)` gruppiert.

## Match-Anweisungen

Verwende `match`, um anhand einer Zeichenkette oder eines Enum-Werts zu verzweigen. Jeder `case` besitzt einen Block, und nur der zutreffende Block wird ausgeführt. Enum-Varianten binden Nutzdaten mit `case Variant(binding) { ... }`. Verwende ein abschließendes `case _` für alle übrigen Werte; bei einem uneingeschränkten `String` ist ein Fallback erforderlich.

```ebi-demo
fn priority(status: String): Number {
    match status {
        case "urgent" { return 0 }
        case "normal" { return 1 }
        case _ { return 2 }
    }
}
priority("urgent")
```

## Schleifen und Module

* `for item in collection { ... }` und `repeat count { ... }` führen begrenzte Vorbereitungsschleifen aus. Rekursion wird zurückgewiesen.
* `import` löst Module relativ zum aktuellen Modul auf und prüft auf Zyklen. Importierte Module spielen Animationen niemals automatisch ab.

## XML-Tag-Syntax

Ein XML-Tag ruft eine beliebige Funktion – ob integrierte [Elemente](elements.md) oder benutzerdefinierte [Funktionen](functions.md) – mit benannten Argumenten auf. Die Funktion kann jeden beliebigen Typ zurückgeben.

```ebi-demo
fn badge(numeric: Number, mode: "short" | "long", label: String, active: Bool): String {
    return "{label} {numeric} {mode} {active}"
}

<badge numeric-1 mode-short label="Take" active />
```

* Ein alleinstehendes `active` übergibt `true`; das Weglassen eines `Bool`-Arguments übergibt `false`. Verwende `active={expression}` für einen berechneten Wert.
* Ein numerisches Argument kann `numeric-1`, `numeric--1` für negative Werte oder eine Einheit wie `width-24pt` verwenden.
* Eine Auswahl aus einer String-Literal-Union kann `mode-short` verwenden. Für einen uneingeschränkten `String` schreibst du `label="Take"`.
* Style-Utilities werden auf dieselben Parameternamen abgebildet – beispielsweise übergibt `w-24` ein `width`-Argument in Punkt.

Verschachtelter Inhalt zwischen Tags wird als Liste `children` übergeben. Einfacher Text in einer Elementliste wird zu einem `Text`-Element; umschließe einen Zeichenkettenausdruck mit geschweiften Klammern (`{"hello"}`), um stattdessen einen `String`-Wert zu übergeben. Generische Funktionen leiten Typargumente aus den Argumenten und Kindelementen ab oder akzeptieren explizite Typargumente direkt am Tag:

```ebi-demo
fn collect<T>(children: List<T>): List<T> { return children }
fn identity<T>(value: T): T { return value }

<collect>
    <identity<Number> value-3 />
    {4}
</collect>
```

Eine Inline-Kindfunktion kann ein festes Element mit animierten Eigenschaften zurückgeben. Übergib diese Werte als `sig`-Parameter und verwende sie bei den Eigenschaften des Kindelements.
