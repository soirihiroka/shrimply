# Tex

`Tex` compose des formules mathématiques dans une Box. Il utilise [RaTeX](https://github.com/erweixin/RaTeX)
et prend en charge [la syntaxe KaTeX](https://katex.org/docs/supported).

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

Utilisez un corps de balisage littéral pour les formules mathématiques sur plusieurs lignes. Dans les chaînes Ebi, préfixez la chaîne
avec `r` pour préserver les accolades et écrivez deux barres obliques inverses pour chaque barre oblique inverse LaTeX,
comme dans `Tex(r"\\sum_{i=1}^n i")`. Ebi utilise le style hors texte par défaut.
Les signes dollar simples ou `\(…\)` sélectionnent le style en ligne. Utilisez `display=false` pour définir
explicitement le style en ligne. `font_size` définit la taille des mathématiques, `color` définit la couleur
de l’encre de la formule et `fill` définit l’arrière-plan de la Box. Les options de Box telles que la marge interne et l’alignement
s’appliquent à l’ensemble de la formule.

Définissez `font` sur `"math"` (par défaut), `"serif"`, `"sans-serif"` ou `"monospace"`.
`font_weight` sélectionne la graisse intégrée la plus proche, avec `400` pour normal et
`700` pour gras. Ces paramètres s’appliquent aux glyphes mathématiques sans style explicite. Les symboles non couverts
utilisent leur police mathématique standard, et la police à chasse fixe intégrée ne dispose que d’une seule graisse.
Utilisez des commandes telles que `\mathcal{F}` et `\mathbb{R}` pour styliser des symboles individuels.

Utilisez `.select(part=...)` pour mettre en surbrillance un fragment mathématique et `.select()` pour effacer
la surbrillance. Passez une nouvelle formule à `.edit(...)` pour la remplacer entièrement, ou ajoutez
`part=` pour remplacer un seul fragment. `occurrence=2` cible le deuxième fragment correspondant
dans l’ordre du source. Sélectionnez un fragment complet, tel que `x^2`, `\alpha`
ou `\frac{1}{2}`. Les modifications conservent les fragments inchangés groupés pendant que l’équation
se réagence. Les délimiteurs s’adaptent à la taille de la formule, et la nouvelle encre apparaît en fondu après
la disparition de l’ancienne encre. Une modification efface la sélection.
