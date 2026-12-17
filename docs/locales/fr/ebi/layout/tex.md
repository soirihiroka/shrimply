# Mathématiques

`Tex` compose des notations mathématiques dans un [Box](../layout.md) grâce à [RaTeX](https://github.com/erweixin/RaTeX) avec la [syntaxe KaTeX](https://katex.org/docs/supported).

```ebi-demo-open
let equation = <Tex font_size={24pt} x_align={Align.Center} y_align={Align.Center}>
    \mathbf{A} = \begin{pmatrix} x^2 & \alpha \\ \beta & \frac{1}{2} \end{pmatrix}
</Tex>
equation.write(duration=750ms)
equation.select(part=r"\\alpha", color=Color("blue2"), duration=350ms)
wait(350ms)
equation.edit(r"\\sqrt{y_1}", part=r"\\alpha", duration=900ms)
wait(650ms)
```

## Composition et polices

- Écrivez du LaTeX multiligne directement comme corps XML de `<Tex>...</Tex>`. Lorsque vous passez une expression de chaîne, utilisez une chaîne brute (`r"..."`) afin que les accolades restent littérales et doublez chaque barre oblique inverse LaTeX, comme dans `Tex(r"\\sum_{i=1}^n i")`.
- `Tex` utilise par défaut le style hors-texte (`display=true`). Encadrez les mathématiques en ligne avec `$...$` / `\(...\)` ou passez `display=false`.
- `font_size` ajuste l’échelle de la formule, `color` définit la couleur de l’encre mathématique, et `fill`, `padding` et l’alignement configurent le `Box` englobant.
- Définissez `font` sur `"math"` (par défaut), `"serif"`, `"sans-serif"` ou `"monospace"`, et `font_weight` sur `400` (normal) ou `700` (gras) pour les glyphes sans style explicite. Les commandes LaTeX explicites telles que `\mathcal{F}` et `\mathbb{R}` utilisent toujours leurs polices de symboles dédiées.

## Sélectionner et modifier des fragments

- Appelez `equation.select(part=r"\\alpha", color=Color("blue2"))` pour colorer une sous-expression complète (telle que `x^2`, `\alpha` ou `\frac{1}{2}`), et `equation.select()` pour effacer la mise en évidence. Passez `occurrence=2` pour cibler la deuxième correspondance dans l’ordre du source.
- Appelez `equation.edit(new_formula)` pour remplacer toute l’expression, ou ajoutez `part=...` (et éventuellement `occurrence=...`) pour remplacer un seul fragment. Les fragments inchangés glissent fluidement vers leur nouvelle position, les délimiteurs se redimensionnent en continu, l’encre de remplacement apparaît en fondu après la disparition de l’encre retirée, et toute sélection active est automatiquement effacée.

## Faire correspondre les termes entre modifications

Passez `matches=[{from=..., to=...}]` à `equation.edit(...)` pour indiquer comment les termes correspondent entre l’ancienne et la nouvelle formule. Une chaîne simple sélectionne la première occurrence ; `{part="x", occurrence=2}` sélectionne une occurrence précise. Les fragments associés de chaque côté doivent être visibles, complets et disjoints :

```ebi-scene
../scenes/tex_matching.ebi
```
