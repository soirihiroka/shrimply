# Expressões de propriedade

Use o botão de código ao lado de uma propriedade do inspetor para controlá-la com
[Ebi](syntax.md). A expressão recebe o `value` normal ou com quadros-chave da propriedade
e é avaliada no tempo atual do clipe; a expressão final produz
o novo valor.

```ebi
value + sin(t)
```

Para sugestões de IA em linha ao editar expressões no desktop, consulte a
[integração com o GitHub Copilot](../editor/integrations/copilot.md).

## Escrevendo expressões

Use `return` quando um script ramificar. Parênteses ao redor das condições são opcionais:

```ebi
if t < 1s {
    return value
} else if t < 2s {
    return value * 2
}
value * 3
```

Use `condition ? yes : no` para escolher um valor; apenas o ramo selecionado é executado:

```ebi
t < 1 ? 0 : 100
```

As expressões de propriedade oferecem suporte a matemática, listas, funções tipadas, variáveis locais e [valores compartilhados](variables.md#sharing-values-between-clips). Construção de cenas, agendamento de animações, leitura de recursos e importações exigem uma [cena do Ebi](elements.md).

Por exemplo, coloque esta expressão em **Position**. Em **Signals**, defina **Gain** para a distância desejada e escolha uma exportação numérica como `wave` para **Level source**. Com os padrões locais, o clipe se move 25 pixels para a direita. Outras expressões e cenas podem usar `offset` como fonte.

```ebi
sig level = reflect(0.25)
let gain = reflect(100)
export sig offset = level * gain
value + [offset, 0]
```

Para compartilhar uma propriedade numérica com quadros-chave sem alterá-la, coloque `export sig amount = value` na primeira linha e `value` na última linha.

## Valores de propriedade

* Números expõem `value` e `x`.
* Vetores 2D e 3D expõem `value` como uma lista numérica de tamanho fixo e fornecem
  `x`, `y` e (para 3D) `z`. Retorne uma lista do mesmo tamanho.
* Cores expõem um `Color` e os canais `r`, `g`, `b` e `a` em `0..1`. Retorne
  uma cor do Ebi, como `Rgb(r, g, b, alpha=0.5)` ou `Hsv(120deg, 0.8, 1)`.
* Booleanos e texto retornam `Bool` e `String`. Para uma escolha discreta, retorne
  sua chave de opção como uma string.

Some um vetor diretamente a uma posição animada:

```ebi
value + [0, sin(t * 4) * 20]
```

## Valores do projeto e tempo

* `t` é o tempo da expressão do clipe (`time` e `local_t` são apelidos). Esses
  valores e `duration` usam o tipo exato `Duration` do Ebi, que é convertido para
  segundos quando usado como `Number`.
* `fps` é a taxa de quadros efetiva usando o tipo exato `Rate`; multiplicar uma
  duração por `fps` resulta na contagem de quadros.
* `canvas_width` e `canvas_height` fornecem as dimensões da tela do projeto.
  `media_width` e `media_height` (apelidos `source_width` / `source_height`)
  fornecem as dimensões da origem ou recorrem à tela do projeto.
* `seed` é um número inteiro determinístico para o item e o tempo atuais.

`frame_index(t, fps)` retorna o índice do quadro correspondente.
`timecode(frame, fps, drop_frame=false)` formata um quadro não negativo como código de tempo SMPTE,
e `timecode_parts` retorna `{hours, minutes, seconds, frames}`:

```ebi
timecode(frame_index(t, fps), fps, drop_frame=true)
```

## Matemática e áudio

`sin`, `cos` e `tan` aceitam radianos ou um ângulo como `45deg`.
`lerp(a, b, progress)` interpola números ou listas numéricas correspondentes. `trunc`
descarta a parte fracionária de um número.

`random()` retorna uma amostra determinística em `[-1, 1)`. `shake()` produz
ruído suave no tempo atual — passe uma fase adimensional para controlar sua taxa
e sementes distintas para eixos independentes:

```ebi
let phase = t * 8
value + [shake(phase, 0), shake(phase, 1)] * 12
```

`vol()` retorna a amplitude de pico atual da mixagem de áudio completa em `0..1`.
`vol([0, 2])` seleciona faixas de áudio com índice baseado em zero. `mouth()` e `mouth([0, 2])`
seguem as mesmas regras de seleção de faixas; consulte [Sincronização labial](lip-sync.md).

## Erros

Quando uma expressão está vazia, desativada, falha ou retorna o tipo errado,
o Shrimply recorre ao valor normal ou com quadros-chave da propriedade.
