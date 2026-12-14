# Tipos de datos

Los tipos integrados incluyen `Number`, `Bool`, `String`, `Color`, unidades
numéricas, `Fraction`, `Element`, `Font`, `Random`, `Option<T>`, `List<T, N>`,
`Array<T>`, `Dict`, `Data`, `DataFrame`, `Curve`, `Texture`, registros,
enumeraciones y uniones de literales.

API detalladas para tipos compuestos y de dominio:

- [Colecciones](types/collections.md) — `List<T, N>`, segmentación (slicing), `Array<T>`, `Dict`, `Counter`, `ChainMap` y `OrderedDict`
- [DataFrames y SQL](types/dataframes-and-sql.md) — `DataFrame`, `Series` y consultas SQL tipadas `query<T>`
- [Colores](types/colors.md) — espacios de color, mezcla, ajustes perceptuales y conversiones
- [Curvas](types/curves.md) — curvas con fotogramas clave y trazados geométricos
- [Texturas](types/textures.md) — creación de `Texture`, filtros, máscaras y composición

## Números, unidades y matemática exacta

- **Aritmética exacta:** los números y el tiempo usan aritmética racional
  comprobada para que las líneas de tiempo nunca acumulen deriva de coma
  flotante. `Fraction(num, den)` expone `.numerator` y `.denominator`.
- **Duraciones:** `0.5s`, `250ms`, `7m`, `4m1s`, `1s250ms` (unidades compuestas
  en orden decreciente `m`, `s`, `ms`).
- **Diseño y ángulos:** `pt`, `px` (`96px == 72pt`), `%`, `deg`. Las unidades
  incompatibles fallan de forma explícita.
- **Vectores y matrices:** las listas (`List`) numéricas admiten aritmética
  elemento a elemento, `dot`, `norm`, `cross` y `concat(a, b)`. Las listas
  anidadas por filas (`List<List<Number, 3>, 2>`) admiten `*` matricial,
  `transpose` e `inverse` (hasta 64×64).

### Conversiones y adaptaciones escalares

Las llamadas a funciones intentan primero una coincidencia exacta de tipos y
luego permiten una conversión escalar compatible por argumento (por ejemplo,
pasar `"1.5"` a un parámetro `Number`). Una cadena no válida falla con un error
de conversión.

- Un `Duration` se convierte a segundos exactos cuando se pasa a un parámetro
  `Number`, se devuelve desde una expresión `Number`, o se mezcla en aritmética
  o comparaciones como `2 + 500ms` o `500ms < 1`. Escalar una duración por un
  número devuelve un `Duration`; dividir dos duraciones devuelve una razón
  adimensional.
- Un `Number` pasado a un parámetro `Duration` se interpreta como segundos
  (`wait(0.5)` espera `500ms`).
- Pasar un `Number` o `Duration` a un parámetro `String` lo formatea como
  `str(value)` (el formato predeterminado de duración usa segundos y
  milisegundos como `"1s500ms"`, o fracciones exactas como `"1/3s"`). Cuando dos
  cláusulas requieren el mismo número de conversiones, Ebi prefiere menos
  conversiones a cadena.

Constructores y analizadores explícitos:

- `float(value)` — analiza cadenas decimales o de duración y convierte
  duraciones a segundos.
- `int(value)` — analiza cadenas enteras o de duración, trunca números hacia
  cero y convierte booleanos a `0` o `1`.
- `bool(value)` — convierte números iguales o distintos de cero y cadenas
  `"false"`/`"true"`.
- `Duration(value)` — convierte segundos o analiza cadenas con unidades como
  `"1s500ms"`.
- `try_int`, `try_float`, `try_bool`, `try_duration` — devuelven `Option<T>`
  cuando el análisis puede fallar.
- `str(value, format=...)` — formatea cualquier valor como texto.

## Cadenas y formato

Las cadenas ordinarias interpolan expresiones y especificaciones de formato al
estilo de Python sin prefijo `f`. Las cadenas sin procesar `r"..."` mantienen
las llaves literales conservando los escapes estándar (`\n`, `\"`). Las llaves
dobles escriben llaves literales. Las comillas triples (`"""..."""` /
`'''...'''`) preservan el texto multilínea.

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

`str(value, format="08b")` usa el mismo formateador (`b`, `o`, `x`, `X`, `d`,
`c`, `f`, `F`, `e`, `E`, `g`, `G`, `%`, `conversion="s"|"r"|"a"`, alineación,
relleno, signo y precisión; la configuración regional `n` se rechaza).

Los métodos de cadena operan sobre valores escalares Unicode: `len()` (o
`len(text)`), `trim()`, `split(separator)` (separador no vacío, conserva los
fragmentos vacíos), `replace(from, to)` y `pad_start` / `pad_end` /
`pad_center(width, fill?)` (relleno de un solo carácter, espacio por defecto).

## Registros, enumeraciones, opciones y uniones

Los tipos de registro son estructurales y se componen con `&` y `-`:

```ebi
type RunInfo = { run: String, n: Number }
type Measurements = { x: Number, y: Number }
type Sample = RunInfo & Measurements
type Coordinates = Sample - RunInfo
```

- Las **enumeraciones** admiten cargas útiles y
  [`match`](syntax.md#match-statements) exhaustivo.
- **`Option<T>`** representa un valor opcional (`Some` / `None`). Usa
  `option.unwrap(default)` para extraer un valor o recurrir a un valor
  predeterminado.
- Las **uniones de literales de cadena** definen conjuntos cerrados de opciones
  y pueden nombrarse con `type`:

```ebi-demo
type Variant = "before" | "after"
fn select_variant(variant: Variant): Variant { return variant }
select_variant("before")
```

La biblioteca estándar proporciona `Easing` y `EditAnimation`, y puedes definir
alias más específicos como `type AnimationType = "type" | "morph"`.

## Valores aleatorios

`Random(seed=42)` crea una fuente aleatoria determinista (la semilla
predeterminada es `0`). Las semillas y los índices de muestra son enteros de 64
bits no negativos. Cada método toma un índice de muestra explícito, por lo que
muestrear en cualquier orden produce resultados idénticos:

```ebi-demo
let rng = Random(seed = 42)
let x = rng.number(0, min = -40%, max = 40%)
let count = rng.integer(1, min = 1, max = 5)
let visible = rng.chance(2, probability = 0.75)
let direction = rng.choose(3, [-1, 1])
{x=x, count=count, visible=visible, direction=direction}
```

`number` e `integer` incluyen `min` y excluyen `max`. Sin límites, `number`
muestrea en `[0, 1)`; pasa límites con unidades coincidentes para muestrear
porcentajes, duraciones o ángulos directamente. `integer` requiere ambos
límites, `chance` recibe una probabilidad en `[0, 1]` y `choose` elige un
elemento de una lista o un array no vacío.
