# Funções

Defina parâmetros tipados e um tipo de retorno para uma função e, em seguida, chame-a pelo nome ou com a [sintaxe de tags XML](syntax.md#xml-tag-syntax).

```ebi-demo
fn double(value: Number): Number { return value * 2 }
double(21)
```

Funções genéricas suportam valores padrão de parâmetros de tipo (`<T = Data>`) e restrições (`<T: Numeric>`). Passe os argumentos de tipo na ordem de declaração ou nomeie-os, como em `choose<Right = String>(...)`. Argumentos posicionais precedem os nomeados. Um argumento de tipo omitido ainda pode ser inferido ou usar seu padrão declarado. Aliases de tipos genéricos também aceitam argumentos nomeados.

## Funções puras e capacidades

As funções são puras por padrão: elas podem ler seus argumentos, valores `let` externos imutáveis e funções auxiliares puras, além de poderem modificar variáveis locais temporárias. Ler ou gravar estado externo, receber sinais dinâmicos ou realizar leituras externas exige capacidades explícitas na declaração:

```ebi
let offset = 2
fn double(value: Number): Number { return value * 2 + offset }

mut count = 0
fn<ref> current_count(): Number { return count }
fn<mut, ref> increment(): Unit { count = count + 1 }
fn introduction(): Animation { return wait(2s) }
```

- `mut` permite parâmetros mutáveis e escritas observáveis.
- `sig` permite parâmetros e retornos de sinais dinâmicos.
- `ref` permite ler estado externo mutável/de sinal ou recursos externos.

As capacidades fazem parte do tipo de uma função (como `fn (value: Number): Number` ou `fn<ref> (): Number`), e quem chama a função deve permitir todas as capacidades exigidas pelas funções chamadas. Expressões booleanas `assert(condition, message=...)` e consultas de dados somente leitura são puras.

## Parâmetros e retornos de sinal

Um parâmetro comum amostra o valor atual no momento da chamada. Marque um parâmetro e um tipo de retorno com `sig` (e dê à função a capacidade `<sig>`) para manter os valores dinâmicos:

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

Um parâmetro `sig` também aceita constantes. Escreva `: sig List<Number>` para retornar uma lista dinâmica.

## Funções anônimas

Funções anônimas usam a mesma sintaxe de parâmetros e retorno tipados e capturam vínculos léxicos:

```ebi-demo
let double = fn (value: Number): Number { return value * 2 }
let answers = [1, 2, 3].map(fn (value: Number): Number {
    return double(value)
})
answers
```

## Aplicação parcial

Forneça um ou mais argumentos nomeados para uma função de cláusula única deixando pelo menos um argumento obrigatório em aberto para criar uma nova função para os parâmetros restantes. O Ebi verifica os tipos dos argumentos vinculados imediatamente. Assim que todos os argumentos obrigatórios são fornecidos, o Ebi chama a função e preenche quaisquer parâmetros opcionais omitidos com seus valores padrão.

```ebi-demo
fn shift(value: Number, offset: Number): Number {
    return value + offset
}

let plus_two = shift(offset = 2)
let operations = { shift = plus_two }
let values = [1, 2, 3].map(operations.shift)
values
```

Argumentos comuns vinculados são amostrados quando a função parcial é criada, enquanto parâmetros `sig` vinculados permanecem dinâmicos. Funções parciais podem ser passadas como argumentos, retornadas, armazenadas em registros ou listas ou passadas para [Shaders de GPU](graphics/shaders.md).

## Cláusulas de função com guarda

Uma função pode declarar múltiplas cláusulas disjuntas selecionadas por literais de string ou refinamentos numéricos:

```ebi-demo
fn delay(time: "1s"): Duration { return 1s }
fn delay(time: "2s"): Duration { return 2s }

fn repetitions(count: Int < 1): Duration { return 0s }
fn repetitions(count: Int >= 1): Duration { return count * 1s }

delay("1s") + repetitions(3)
```

`Int` é um refinamento inteiro de `Number`. Comparações exigem unidades correspondentes (como `Duration <= 1s`). Os domínios das cláusulas devem ser comprovadamente disjuntos — cláusulas sobrepostas geram erro de compilação em vez de serem resolvidas pela ordem no código-fonte.

## Documentação de funções

Coloque linhas de comentário consecutivas com `#` ou `##` diretamente acima de uma declaração de função para documentá-la. O servidor de linguagem renderiza o resumo em Markdown no hover, no preenchimento automático e na ajuda de assinatura. Use `@param` para parâmetros, `@returns` para o resultado e `@example` para exemplos:

```ebi
## Offset a position by the scene margin.
## @param position - The original horizontal position.
## @returns The position with the margin added.
fn inset(position: Length): Length { return position + 8pt }
```

Escreva comentários de documentação separados acima das cláusulas sobrecarregadas para descrever cada cláusula.
