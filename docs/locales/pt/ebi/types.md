# Tipos de dados

Os tipos integrados incluem `Number`, `Bool`, `String`, `Color`, unidades
numéricas, `Fraction`, `Element`, `Font`, `Random`, `Option<T>`, `List<T, N>`,
`Array<T>`, `Dict`, `Data`, `DataFrame`, `Curve`, `Texture`, registros, enums e
uniões literais.

APIs detalhadas para tipos compostos e de domínio:

- [Coleções](types/collections.md) — `List<T, N>`, fatiamento (slicing), `Array<T>`, `Dict`, `Counter`, `ChainMap` e `OrderedDict`
- [DataFrames e SQL](types/dataframes-and-sql.md) — `DataFrame`, `Series` e consultas SQL tipadas com `query<T>`
- [Cores](types/colors.md) — espaços de cores, mistura, ajustes perceptuais e conversões
- [Curvas](types/curves.md) — curvas com quadros-chave e caminhos geométricos
- [Texturas](types/textures.md) — criação de `Texture`, filtros, máscaras e composição

## Números, unidades e matemática exata

- **Aritmética exata:** números e tempo usam aritmética racional verificada
  para que linhas do tempo nunca acumulem erro de ponto flutuante.
  `Fraction(num, den)` expõe `.numerator` e `.denominator`.
- **Durações:** `0.5s`, `250ms`, `7m`, `4m1s`, `1s250ms` (unidades compostas em
  ordem decrescente de `m`, `s`, `ms`).
- **Layout e ângulos:** `pt`, `px` (`96px == 72pt`), `%`, `deg`. Unidades
  incompatíveis falham explicitamente.
- **Vetores e matrizes:** `List`s numéricas suportam aritmética elemento a
  elemento, `dot`, `norm`, `cross` e `concat(a, b)`. Listas aninhadas em ordem
  de linha (row-major, `List<List<Number, 3>, 2>`) suportam multiplicação
  matricial `*`, `transpose` e `inverse` (até 64×64).

### Coerções e conversões escalares

As chamadas de função tentam primeiro uma correspondência exata de tipo e, em
seguida, permitem uma coerção escalar suportada por argumento (por exemplo,
passar `"1.5"` para um parâmetro `Number`). Uma string inválida falha com um
erro de conversão.

- Um `Duration` é convertido para segundos exatos quando passado para um
  parâmetro `Number`, retornado de uma expressão `Number` ou combinado em
  operações aritméticas/comparações como `2 + 500ms` ou `500ms < 1`.
  Multiplicar uma duração por um número retorna um `Duration`; dividir duas
  durações retorna uma razão sem unidade.
- Um `Number` passado para um parâmetro `Duration` é interpretado como
  segundos (`wait(0.5)` aguarda `500ms`).
- Passar um `Number` ou `Duration` para um parâmetro `String` o formata como
  `str(value)` (a formatação padrão de duração usa segundos e milissegundos,
  como `"1s500ms"`, ou frações exatas como `"1/3s"`). Quando duas cláusulas
  exigem o mesmo número de coerções, Ebi prefere menos conversões para string.

Construtores e analisadores (parsers) explícitos:

- `float(value)` — analisa strings decimais ou de duração e converte durações
  para segundos.
- `int(value)` — analisa strings de inteiros ou de duração, trunca números em
  direção a zero e converte booleanos para `0` ou `1`.
- `bool(value)` — converte números zero/não zero e strings `"false"`/`"true"`.
- `Duration(value)` — converte segundos ou analisa strings com unidades, como
  `"1s500ms"`.
- `try_int`, `try_float`, `try_bool`, `try_duration` — retornam `Option<T>`
  quando a análise puder falhar.
- `str(value, format=...)` — formata qualquer valor como texto.

## Strings e formatação

Strings comuns interpolam expressões e especificações de formato no estilo
Python sem o prefixo `f`. Strings brutas `r"..."` mantêm chaves literais
enquanto preservam escapes padrão (`\n`, `\"`). Chaves duplas escrevem chaves
literais. Aspas triplas (`"""..."""` / `'''...'''`) preservam texto em várias
linhas.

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

`str(value, format="08b")` usa o mesmo formatador (`b`, `o`, `x`, `X`, `d`, `c`,
`f`, `F`, `e`, `E`, `g`, `G`, `%`, `conversion="s"|"r"|"a"`, alinhamento,
preenchimento, sinal e precisão; a localidade `n` é rejeitada).

Os métodos de string operam em valores escalares Unicode: `len()` (ou
`len(text)`), `trim()`, `split(separator)` (separador não vazio, preserva
partes vazias), `replace(from, to)` e `pad_start` / `pad_end` /
`pad_center(width, fill?)` (preenchimento de um único caractere, espaço por
padrão).

## Registros, enums, opções e uniões

Tipos de registro são estruturais e se compõem com `&` e `-`:

```ebi
type RunInfo = { run: String, n: Number }
type Measurements = { x: Number, y: Number }
type Sample = RunInfo & Measurements
type Coordinates = Sample - RunInfo
```

- **Enums** suportam cargas úteis (payloads) e
  [`match`](syntax.md#match-statements) exaustivo.
- **`Option<T>`** representa um valor opcional (`Some` / `None`). Use
  `option.unwrap(default)` para extrair um valor ou recorrer a um padrão.
- **Uniões de literais de string** definem conjuntos fechados de escolhas e
  podem ser nomeadas com `type`:

```ebi-demo
type Variant = "before" | "after"
fn select_variant(variant: Variant): Variant { return variant }
select_variant("before")
```

A biblioteca padrão fornece `Easing` e `EditAnimation`, e você pode definir
apelidos mais restritos, como `type AnimationType = "type" | "morph"`.

## Valores aleatórios

`Random(seed=42)` cria uma fonte aleatória determinística (a semente padrão é
`0`). Sementes e índices de amostra são inteiros de 64 bits não negativos.
Cada método recebe um índice de amostra explícito, de modo que amostrar em
qualquer ordem produz resultados idênticos:

```ebi-demo
let rng = Random(seed = 42)
let x = rng.number(0, min = -40%, max = 40%)
let count = rng.integer(1, min = 1, max = 5)
let visible = rng.chance(2, probability = 0.75)
let direction = rng.choose(3, [-1, 1])
{x=x, count=count, visible=visible, direction=direction}
```

`number` e `integer` incluem `min` e excluem `max`. Sem limites, `number`
amostra `[0, 1)`; passe limites com unidades correspondentes para amostrar
porcentagens, durações ou ângulos diretamente. `integer` exige ambos os limites,
`chance` recebe uma probabilidade em `[0, 1]` e `choose` escolhe um item de uma
lista ou array não vazio.
