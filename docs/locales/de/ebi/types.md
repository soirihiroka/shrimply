# Datentypen

Zu den integrierten Typen gehören `Number`, `Bool`, `String`, `Color`, numerische Einheiten, `Fraction`, `Element`, `Font`, `Random`, `Option<T>`, `List<T, N>`, `Array<T>`, `Dict`, `Data`, `DataFrame`, `Curve`, `Texture`, Records, Enums und Literal-Unions.

Detaillierte APIs für zusammengesetzte und domänenspezifische Typen:

- [Sammlungen](types/collections.md) – `List<T, N>`, Slicing, `Array<T>`, `Dict`, `Counter`, `ChainMap` und `OrderedDict`
- [DataFrames und SQL](types/dataframes-and-sql.md) – `DataFrame`, `Series` und typisierte `query<T>`-SQL-Abfragen
- [Farben](types/colors.md) – Farbräume, Mischen, wahrnehmungsbezogene Anpassungen und Konvertierungen
- [Kurven](types/curves.md) – Keyframe-Kurven und geometrische Pfade
- [Texturen](types/textures.md) – Erstellung von `Texture`, Filter, Masken und Compositing

## Zahlen, Einheiten und exakte Mathematik

- **Exakte Arithmetik:** Zahlen und Zeitwerte verwenden geprüfte rationale Arithmetik, sodass auf Zeitleisten niemals Gleitkomma-Abweichungen entstehen. `Fraction(num, den)` stellt `.numerator` und `.denominator` bereit.
- **Dauern:** `0.5s`, `250ms`, `7m`, `4m1s`, `1s250ms` (zusammengesetzte Einheiten in absteigender Reihenfolge `m`, `s`, `ms`).
- **Layout und Winkel:** `pt`, `px` (`96px == 72pt`), `%`, `deg`. Nicht zusammenpassende Einheiten schlagen explizit fehl.
- **Vektoren und Matrizen:** Numerische `List`-Werte unterstützen punktweise Arithmetik, `dot`, `norm`, `cross` und `concat(a, b)`. Zeilenweise verschachtelte Listen (`List<List<Number, 3>, 2>`) unterstützen Matrixmultiplikation `*`, `transpose` und `inverse` (bis zu 64×64).

### Skalare Casts und Konvertierungen

Funktionsaufrufe versuchen zunächst eine exakte Typübereinstimmung und erlauben danach einen unterstützten skalaren Cast pro Argument (zum Beispiel die Übergabe von `"1.5"` an einen `Number`-Parameter). Eine ungültige Zeichenkette schlägt mit einem Konvertierungsfehler fehl.

- Eine `Duration` wird in exakte Sekunden umgewandelt, wenn sie an einen `Number`-Parameter übergeben, von einem `Number`-Ausdruck zurückgegeben oder in Berechnungen bzw. Vergleichen wie `2 + 500ms` oder `500ms < 1` verwendet wird. Das Skalieren einer Dauer mit einer Zahl ergibt eine `Duration`; das Dividieren zweier Dauern ergibt ein einheitenloses Verhältnis.
- Eine `Number`, die an einen `Duration`-Parameter übergeben wird, wird als Sekunden interpretiert (`wait(0.5)` wartet `500ms`).
- Wird eine `Number` oder `Duration` an einen `String`-Parameter übergeben, wird sie wie mit `str(value)` formatiert (die Standardformatierung für Dauern verwendet Sekunden und Millisekunden wie `"1s500ms"` oder exakte Brüche wie `"1/3s"`). Wenn zwei Klauseln gleich viele Casts erfordern, bevorzugt Ebi weniger Zeichenketten-Konvertierungen.

Explizite Konstruktoren und Parser:

- `float(value)` – parst Dezimal- oder Dauer-Zeichenketten und wandelt Dauern in Sekunden um.
- `int(value)` – parst Ganzzahl- oder Dauer-Zeichenketten, schneidet Zahlen in Richtung null ab und wandelt Wahrheitswerte in `0` oder `1` um.
- `bool(value)` – wandelt Zahlen gleich null / ungleich null sowie die Zeichenketten `"false"`/`"true"` um.
- `Duration(value)` – wandelt Sekunden um oder parst Zeichenketten mit Einheiten wie `"1s500ms"`.
- `try_int`, `try_float`, `try_bool`, `try_duration` – geben `Option<T>` zurück, wenn das Parsen fehlschlagen kann.
- `str(value, format=...)` – formatiert jeden beliebigen Wert als Text.

## Zeichenketten und Formatierung

Gewöhnliche Zeichenketten interpolieren Ausdrücke und Formatangaben im Python-Stil ohne `f`-Präfix. Rohe `r"..."`-Zeichenketten behandeln geschweifte Klammern wörtlich, behalten aber Standard-Escape-Sequenzen (`\n`, `\"`) bei. Doppelte geschweifte Klammern schreiben wörtliche geschweifte Klammern. Dreifache Anführungszeichen (`"""..."""` / `'''...'''`) erhalten mehrzeiligen Text.

```ebi-demo
let num = 42
let binary = "bits={num:08b}"
let fraction = "share={0.125:.1%}"
let literal = r"{this is literal text}"
mut count = 1
sig caption = "count={count}"
count = 2
{binary=binary, fraction=fraction, literal=literal, caption=caption}
```

`str(value, format="08b")` verwendet denselben Formatierer (`b`, `o`, `x`, `X`, `d`, `c`, `f`, `F`, `e`, `E`, `g`, `G`, `%`, `conversion="s"|"r"|"a"`, Ausrichtung, Füllzeichen, Vorzeichen und Genauigkeit; das Gebietsschema `n` wird abgelehnt).

Zeichenkettenmethoden arbeiten auf Unicode-Skalarwerten: `len()` (oder `len(text)`), `trim()`, `split(separator)` (nicht-leeres Trennzeichen, behält leere Teile bei), `replace(from, to)` sowie `pad_start` / `pad_end` / `pad_center(width, fill?)` (einzelnes Füllzeichen, standardmäßig ein Leerzeichen).

## Records, Enums, Options und Unions

Record-Typen sind strukturell und lassen sich mit `&` und `-` zusammensetzen:

```ebi
type RunInfo = { run: String, n: Number }
type Measurements = { x: Number, y: Number }
type Sample = RunInfo & Measurements
type Coordinates = Sample - RunInfo
```

- **Enums** unterstützen Nutzdaten und erschöpfendes [`match`](syntax.md#match-statements).
- **`Option<T>`** repräsentiert einen optionalen Wert (`Some` / `None`). Verwende `option.unwrap(default)`, um einen Wert zu entnehmen oder auf einen Standardwert zurückzufallen.
- **String-Literal-Unions** definieren geschlossene Auswahlmengen und können mit `type` benannt werden:

```ebi-demo
type Variant = "before" | "after"
fn select_variant(variant: Variant): Variant { return variant }
select_variant("before")
```

Die Standardbibliothek stellt `Easing` und `EditAnimation` bereit, und du kannst engere Aliase wie `type AnimationType = "type" | "morph"` definieren.

## Zufallswerte

`Random(seed=42)` erstellt eine deterministische Zufallsquelle (der Seed ist standardmäßig `0`). Seeds und Sample-Indizes sind nichtnegative 64-Bit-Ganzzahlen. Jede Methode nimmt einen expliziten Sample-Index entgegen, sodass das Ziehen von Samples in beliebiger Reihenfolge identische Ergebnisse liefert:

```ebi-demo
let rng = Random(seed = 42)
let x = rng.number(0, min = -40%, max = 40%)
let count = rng.integer(1, min = 1, max = 5)
let visible = rng.chance(2, probability = 0.75)
let direction = rng.choose(3, [-1, 1])
{x=x, count=count, visible=visible, direction=direction}
```

`number` und `integer` schließen `min` ein und `max` aus. Ohne Grenzen zieht `number` Werte aus `[0, 1)`; übergib passende Einheiten als Grenzen, um direkt Prozentwerte, Dauern oder Winkel zu ziehen. `integer` erfordert beide Grenzen, `chance` erwartet eine Wahrscheinlichkeit in `[0, 1]`, und `choose` wählt ein Element aus einer nicht-leeren Liste oder einem nicht-leeren Array aus.
