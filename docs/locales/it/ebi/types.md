# Tipi di dati

I tipi integrati includono `Number`, `Bool`, `String`, `Color`, unità numeriche, `Fraction`, `Element`, `Font`, `Random`, `Option<T>`, `List<T, N>`, `Array<T>`, `Dict`, `Data`, `DataFrame`, `Curve`, `Texture`, record, enum e unioni letterali.

API dettagliate per i tipi composti e di dominio:

- [Collezioni](types/collections.md) — `List<T, N>`, slicing, `Array<T>`, `Dict`, `Counter`, `ChainMap` e `OrderedDict`
- [DataFrame e SQL](types/dataframes-and-sql.md) — `DataFrame`, `Series` e query SQL tipizzate `query<T>`
- [Colori](types/colors.md) — spazi colore, miscelazione, regolazioni percettive e conversioni
- [Curve](types/curves.md) — curve con fotogrammi chiave e tracciati geometrici
- [Texture](types/textures.md) — creazione di `Texture`, filtri, maschere e compositing

## Numeri, unità e matematica esatta

- **Aritmetica esatta:** i numeri e il tempo usano l'aritmetica razionale controllata in modo che le sequenze non accumulino mai deriva in virgola mobile. `Fraction(num, den)` espone `.numerator` e `.denominator`.
- **Durate:** `0.5s`, `250ms`, `7m`, `4m1s`, `1s250ms` (unità composte in ordine decrescente `m`, `s`, `ms`).
- **Layout e angoli:** `pt`, `px` (`96px == 72pt`), `%`, `deg`. Le unità incompatibili falliscono esplicitamente.
- **Vettori e matrici:** le `List` numeriche supportano l'aritmetica punto per punto, `dot`, `norm`, `cross` e `concat(a, b)`. Le liste annidate in ordine per righe (`List<List<Number, 3>, 2>`) supportano `*` tra matrici, `transpose` e `inverse` (fino a 64×64).

### Cast scalari e conversioni

Le chiamate a funzione tentano prima una corrispondenza esatta del tipo, poi consentono un cast scalare supportato per argomento (ad esempio, passando `"1.5"` a un parametro `Number`). Una stringa non valida fallisce con un errore di conversione.

- Un valore `Duration` viene convertito in secondi esatti quando viene passato a un parametro `Number`, restituito da un'espressione `Number` o combinato in operazioni aritmetiche/confronti come `2 + 500ms` o `500ms < 1`. Moltiplicare una durata per un numero restituisce un `Duration`; dividere due durate restituisce un rapporto adimensionale.
- Un `Number` passato a un parametro `Duration` viene interpretato come secondi (`wait(0.5)` attende `500ms`).
- Passare un `Number` o un `Duration` a un parametro `String` lo formatta come `str(value)` (la formattazione predefinita della durata usa secondi e millisecondi come `"1s500ms"`, oppure frazioni esatte come `"1/3s"`). Quando due clausole richiedono lo stesso numero di cast, Ebi preferisce il minor numero di conversioni in stringa.

Costruttori e parser espliciti:

- `float(value)` — analizza stringhe decimali o di durata e converte le durate in secondi.
- `int(value)` — analizza stringhe intere o di durata, tronca i numeri verso lo zero e converte i booleani in `0` o `1`.
- `bool(value)` — converte numeri uguali o diversi da zero e stringhe `"false"`/`"true"`.
- `Duration(value)` — converte secondi o analizza stringhe con unità come `"1s500ms"`.
- `try_int`, `try_float`, `try_bool`, `try_duration` — restituiscono `Option<T>` quando l'analisi può fallire.
- `str(value, format=...)` — formatta qualsiasi valore come testo.

## Stringhe e formattazione

Le stringhe ordinarie interpolano espressioni e specifiche di formato in stile Python senza prefisso `f`. Le stringhe grezze `r"..."` mantengono letterali le parentesi graffe conservando al contempo gli escape standard (`\n`, `\"`). Le doppie parentesi graffe scrivono parentesi graffe letterali. Le virgolette triple (`"""..."""` / `'''...'''`) preservano il testo su più righe.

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

`str(value, format="08b")` usa lo stesso formattatore (`b`, `o`, `x`, `X`, `d`, `c`, `f`, `F`, `e`, `E`, `g`, `G`, `%`, `conversion="s"|"r"|"a"`, allineamento, riempimento, segno e precisione; l'impostazione locale `n` è rifiutata).

I metodi delle stringhe operano su valori scalari Unicode: `len()` (o `len(text)`), `trim()`, `split(separator)` (separatore non vuoto, preserva le parti vuote), `replace(from, to)` e `pad_start` / `pad_end` / `pad_center(width, fill?)` (riempimento di un singolo carattere, spazio per impostazione predefinita).

## Record, enum, opzioni e unioni

I tipi record sono strutturali e si compongono con `&` e `-`:

```ebi
type RunInfo = { run: String, n: Number }
type Measurements = { x: Number, y: Number }
type Sample = RunInfo & Measurements
type Coordinates = Sample - RunInfo
```

- Gli **enum** supportano i payload e il costrutto [`match`](syntax.md#match-statements) esaustivo.
- **`Option<T>`** rappresenta un valore opzionale (`Some` / `None`). Usa `option.unwrap(default)` per estrarre un valore o ripiegare su un valore predefinito.
- Le **unioni di stringhe letterali** definiscono insiemi chiusi di scelte e possono essere nominate con `type`:

```ebi-demo
type Variant = "before" | "after"
fn select_variant(variant: Variant): Variant { return variant }
select_variant("before")
```

La libreria standard fornisce `Easing` ed `EditAnimation`, e puoi definire alias più ristretti come `type AnimationType = "type" | "morph"`.

## Valori casuali

`Random(seed=42)` crea una sorgente casuale deterministica (il seed predefinito è `0`). I seed e gli indici di campionamento sono interi a 64 bit non negativi. Ogni metodo accetta un indice di campionamento esplicito, quindi campionare in qualsiasi ordine produce risultati identici:

```ebi-demo
let rng = Random(seed = 42)
let x = rng.number(0, min = -40%, max = 40%)
let count = rng.integer(1, min = 1, max = 5)
let visible = rng.chance(2, probability = 0.75)
let direction = rng.choose(3, [-1, 1])
{x=x, count=count, visible=visible, direction=direction}
```

`number` e `integer` includono `min` ed escludono `max`. Senza limiti, `number` campiona `[0, 1)`; passa limiti con unità corrispondenti per campionare direttamente percentuali, durate o angoli. `integer` richiede entrambi i limiti, `chance` accetta una probabilità in `[0, 1]` e `choose` sceglie un elemento da una lista o da un array non vuoto.
