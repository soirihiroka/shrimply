# Migrando do After Effects

As expressões do After Effects usam JavaScript ou ExtendScript. As expressões do Shrimply
usam [Ebi](syntax.md). Os exemplos abaixo traduzem padrões comuns.

`value` é a propriedade antes da expressão. `t` é o tempo exato do clipe.
Quando uma expressão precisa de um número simples, o Ebi usa seu valor em segundos. Consulte
[Expressões de propriedade](expressions.md) para ver as entradas e funções disponíveis.

## Movimento contínuo

Isto gira 40 graus por segundo:

<div class="code-comparison">

<figure>
<figcaption>After Effects</figcaption>

```javascript
time * 40
```

</figure>

<figure>
<figcaption>Shrimply</figcaption>

```ebi
t * 40
```

</figure>

</div>

## Variáveis

- `let` captura um instantâneo quando a vinculação é executada. Use-o para valores que deseja manter.
- `mut` cria uma variável que você pode reatribuir.
- `sig` cria uma fórmula dinâmica em uma cena do Ebi. Quando um valor do qual ela depende
  muda, o sinal usa o novo valor. Expressões de propriedade já são executadas
  a cada amostra, portanto use `let` e `mut` nessas expressões. Consulte
  [Vinculações e reatividade](variables.md#bindings-and-reactivity).

<div class="code-comparison">

<figure>
<figcaption>After Effects</figcaption>

```javascript
speed = 40;
speed = 20;
time * speed
```

</figure>

<figure>
<figcaption>Shrimply</figcaption>

```ebi
let initial_speed = 40
mut speed = initial_speed
speed = 20
t * speed
```

</figure>

</div>

## Wiggle e shake

`wiggle(frequency, amount)` varia em torno do valor atual. Multiplique
o tempo em segundos pela frequência. Escale o resultado de `shake` pelo
valor de `amount` e some-o ao valor atual.

<div class="code-comparison">

<figure>
<figcaption>After Effects</figcaption>

```javascript
wiggle(5, 20)
```

</figure>

<figure>
<figcaption>Shrimply</figcaption>

```ebi
value + shake(t * 5) * 20
```

</figure>

</div>

Para uma propriedade 2D, dê a cada eixo sua própria semente:

```ebi
[
  x + shake(t * 5, 0) * 20,
  y + shake(t * 5, 1) * 20
]
```

## Oscilação

<div class="code-comparison">

<figure>
<figcaption>After Effects</figcaption>

```javascript
value + Math.sin(time * 4) * 20
```

</figure>

<figure>
<figcaption>Shrimply</figcaption>

```ebi
value + sin(t * 4) * 20
```

</figure>

</div>

## Remapeamento de valores

`lerp` com um valor de progresso limitado substitui `linear`. Isto move de
0 a 100 ao longo de dois segundos:

<div class="code-comparison">

<figure>
<figcaption>After Effects</figcaption>

```javascript
linear(time, 0, 2, 0, 100)
```

</figure>

<figure>
<figcaption>Shrimply</figcaption>

```ebi
lerp(0, 100, clamp(t / 2s, 0, 1))
```

</figure>

</div>

## Condições

<div class="code-comparison">

<figure>
<figcaption>After Effects</figcaption>

```javascript
time < 1 ? 0 : 100
```

</figure>

<figure>
<figcaption>Shrimply</figcaption>

```ebi
t < 1 ? 0 : 100
```

</figure>

</div>

## O que o Shrimply não tem

Não há `thisComp`, `thisLayer` nem vínculo com outra propriedade.
Expressões não conseguem ler quadros-chave, portanto `loopIn()`, `loopOut()` e
`valueAtTime()` não têm o que chamar.

Para colocar em loop um clipe que ofereça suporte a uma estratégia de repetição, abra **Opções → Repetir** no inspetor
e defina **Estratégia** como **Repetir** ou **Pingue-pongue**.
