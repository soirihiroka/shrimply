# Depuis After Effects

Les expressions d’After Effects utilisent JavaScript ou ExtendScript. Les expressions de Shrimply
utilisent [Ebi](syntax.md). Les exemples ci-dessous traduisent les motifs courants.

`value` est la propriété avant l’expression. `t` est le temps exact du clip.
Lorsqu’une expression a besoin d’un simple nombre, Ebi utilise sa valeur en secondes. Consultez
[Expressions de propriété](expressions.md) pour connaître les entrées et fonctions disponibles.

## Mouvement continu

Ceci effectue une rotation de 40 degrés par seconde :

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

## Variables

- `let` capture un instantané lorsque la liaison s’exécute. Utilisez-le pour les valeurs que vous souhaitez conserver.
- `mut` crée une variable que vous pouvez réassigner.
- `sig` crée une formule dynamique dans une scène Ebi. Lorsqu’une valeur dont il dépend
  change, le signal utilise la nouvelle valeur. Les expressions de propriété s’exécutent déjà
  à chaque échantillon, utilisez donc `let` et `mut` dans ces expressions. Voir
  [Liaisons et réactivité](variables.md#bindings-and-reactivity).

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

## Tremblement (wiggle et shake)

`wiggle(frequency, amount)` varie autour de la valeur courante. Multipliez
le temps en secondes par la fréquence. Mettez à l’échelle le résultat de `shake` selon
l’amplitude et ajoutez-le à la valeur courante.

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

Pour une propriété 2D, attribuez à chaque axe sa propre graine :

```ebi
[
  x + shake(t * 5, 0) * 20,
  y + shake(t * 5, 1) * 20
]
```

## Oscillation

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

## Remappage de valeurs

`lerp` avec une valeur de progression bornée remplace `linear`. Ceci passe de
0 à 100 sur deux secondes :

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

## Conditions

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

## Ce que Shrimply ne possède pas

Il n’existe pas de `thisComp`, `thisLayer` ni de lien vers une autre propriété.
Les expressions ne peuvent pas lire les images clés ; `loopIn()`, `loopOut()` et
`valueAtTime()` n’ont donc rien à appeler.

Pour mettre en boucle un clip prenant en charge une stratégie de répétition, ouvrez **Options → Répétition** dans l’inspecteur
et définissez **Stratégie** sur **Répéter** ou **Ping-pong**.
