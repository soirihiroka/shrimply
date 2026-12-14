# Sintaxe

## Instruções, blocos e comentários

* Blocos usam chaves `{ ... }`. A indentação é meramente estética.
* Termine uma instrução com ponto e vírgula ou com uma quebra de linha onde o
  próximo token não possa continuá-la. Uma nova linha iniciada com `(` ou `[`
  continua uma expressão de chamada ou indexação; use ponto e vírgula para
  iniciar uma instrução separada nesse caso.
* Mantenha o valor de retorno na mesma linha de `return`, ou abra um parêntese
  nessa linha para um valor em várias linhas. Um `return` sem valor produz
  `Unit`.
* Comentários começam com `#` fora de strings e vão até o final da linha (cores
  hexadecimais devem estar entre aspas: `Color("#3584e4")`). Linhas
  consecutivas com `#` ou `##` acima de uma função tornam-se
  [documentação de funções](functions.md#function-documentation).
* Argumentos nomeados e valores de registro usam `=` (`wait(duration=1s)`,
  `{ field = value }`). Dois-pontos declaram tipos (`name: Type`) e separam
  entradas de dicionário (`{"key": value}`).
* Em assinaturas, `?` marca um argumento opcional (`name?: String`).
* `"home" / "user"` une segmentos de caminho usando as regras de caminho da
  plataforma hospedeira (`"home/user"` no Unix, `home\user` no Windows).

## Condicionais

Use `if ready { ... }` ou `if (ready) { ... }`, e encadeie ramificações com
`else if`. Use `ready ? 1 : 0` para escolher um valor; apenas a ramificação
selecionada é executada. Condicionais aninhadas como `a ? 1 : b ? 2 : 3`
agrupam-se como `a ? 1 : (b ? 2 : 3)`.

## Instruções match

Use `match` para ramificar com base em um valor de string ou enum. Cada `case`
tem um bloco, e apenas o bloco correspondente é executado. Variantes de enum
vinculam cargas úteis (payloads) com `case Variant(binding) { ... }`. Use um
`case _` final para quaisquer valores restantes; para uma `String` sem
restrições, um caso padrão é obrigatório.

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

## Laços e módulos

* `for item in collection { ... }` e `repeat count { ... }` executam laços de
  preparação limitados. Recursão é rejeitada.
* `import` resolve módulos de forma relativa ao módulo atual e verifica a
  existência de ciclos. Módulos importados nunca reproduzem animações
  automaticamente.

## Sintaxe de tags XML

Uma tag XML chama qualquer função — [elementos](elements.md) integrados ou
[funções](functions.md) definidas pelo usuário — com argumentos nomeados. A
função pode retornar qualquer tipo.

```ebi-demo
fn badge(numeric: Number, mode: "short" | "long", label: String, active: Bool): String {
    return "{label} {numeric} {mode} {active}"
}

<badge numeric-1 mode-short label="Take" active />
```

* Um `active` isolado fornece `true`; omitir um argumento `Bool` fornece
  `false`. Use `active={expression}` para um valor computado.
* Um argumento numérico pode usar `numeric-1`, `numeric--1` para valores
  negativos ou uma unidade como `width-24pt`.
* Uma escolha de união de literais de string pode usar `mode-short`. Para uma
  `String` sem restrições, escreva `label="Take"`.
* Utilitários de estilo mapeiam para os mesmos nomes de parâmetro — por exemplo,
  `w-24` fornece um argumento `width` em pontos.

O conteúdo aninhado entre tags é passado como a lista `children`. Texto simples
em uma lista de elementos torna-se um elemento `Text`; envolva uma expressão de
string em chaves (`{"hello"}`) para passar um valor `String`. Funções
genéricas inferem argumentos de tipo a partir dos argumentos e dos filhos, ou
aceitam argumentos de tipo explícitos na tag:

```ebi-demo
fn collect<T>(children: List<T>): List<T> { return children }
fn identity<T>(value: T): T { return value }

<collect>
    <identity<Number> value-3 />
    {4}
</collect>
```

Uma função filha em linha pode retornar um elemento fixo com propriedades
animadas. Passe esses valores como parâmetros `sig` e use-os nas propriedades
do elemento filho.
