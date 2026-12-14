# Code

```ebi-demo-open
type PreviewEdit = "type" | "morph"
let effect: PreviewEdit = "type"
let pattern = r"0[0-9]"
let replacement = "04"
mut row = 1
mut column = 1
mut cursor_shape: "block" | "bar" = "block"
sig cursors: List<TextCursor> = [TextCursor(row, column, shape=cursor_shape)]
fn highlight(radius: Length): CodeTheme {
    return CodeTheme(selection=Color("#3584e470"), inactive_opacity=0.65, selection_radius=radius)
}

let view = <Code lang="python" width={84%} h-134 font_size={13pt} line_height={18pt}
    theme={highlight(0pt)} cursors={cursors} line_numbers={true} scope_indicators={true}
    position={[0pt, -14pt]} x_align={Align.Center} y_align={Align.Center}>
    def summarize(items):
        total = sum(items)
        return f"{total:02}"

    def report(items):
        label = summarize(items)
        return f"Total: {label}"
</Code>
let command_hint = <Text font={Font(["monospace"])} font_size={14pt} fill="blue2"
    position={[0pt, 81pt]} x_align={Align.Center} y_align={Align.Center}>NORMAL</Text>
view
command_hint
wait(450ms)
command_hint.edit("3Gf0v")
row = 3
column = 21
view.range(regex="0", within=view.range(name="summarize")).select(duration=250ms, ease="smooth")
wait(350ms)
command_hint.edit("l")
column = 22
view.range(regex=pattern).select(duration=250ms, ease="smooth")
view.style(theme=highlight(2pt), duration=500ms, ease="smooth")
wait(400ms)
command_hint.edit("<Esc>")
view.select(duration=200ms)
command_hint.edit(":%s/" + pattern + "/" + replacement + "/")
view.range(regex=pattern).select(duration=250ms, ease="smooth")
wait(650ms)
cursor_shape = "bar"
view.range(regex=pattern).edit(code=replacement, duration=750ms, animation=effect)
wait(400ms)
cursor_shape = "block"
command_hint.edit("ggzc")
row = 1
column = 1
view.range(name="summarize").fold(duration=150ms, ease="smooth")
wait(650ms)
command_hint.edit("zo")
view.range(name="summarize").unfold(duration=150ms, ease="smooth")
wait(900ms)
```

L’aperçu suit une séquence d’édition Vim. `v` démarre une sélection par caractère,
`l` l’étend, `:%s` remplace la correspondance d’expression régulière, et `zc` et `zo`
ferment et ouvrent le repli `summarize`. Modifiez `replacement` ou essayez
`effect = "morph"` dans le code source.

Indiquez un attribut `lang` pour du code en ligne et passez-le via `code={source}`
ou sous forme de corps XML littéral. Utilisez `src="file.py"` pour charger un fichier
relativement au source de la scène.
Des dimensions fixes permettent de [faire défiler](elements/box.md#scrolling) ou de [passer à la ligne automatiquement](elements/text.md).

Un élément `Code` utilise une police à chasse fixe par défaut. `Text` utilise une police sans empattement par défaut.

Les deux acceptent une liste de curseurs. Les lignes et colonnes commencent à 1. Un curseur `"bar"`
marque un point d’insertion. Un curseur `"block"` couvre le caractère suivant par
défaut. Définissez `color`, `width` ou `radius` pour personnaliser l’une ou l’autre forme.

```ebi
<Text cursors={[
    TextCursor(1, 1, shape="block", color=Color("#62a0ea66")),
    TextCursor(1, 6, width=2pt, radius=1pt),
]}>Ready</Text>
```

## Correctifs et modifications

`CodeStyle`, `CodeTheme` et `CodeSpan` désignent les enregistrements renvoyés par les
constructeurs du même nom. `Text.edit` et `Code.edit` ont une durée par défaut de `0s`.
Le pliage et le dépliage durent `100ms` par défaut. Les autres méthodes temporisées durent `300ms` par défaut.
Définissez `ease` pour modifier le rythme d’une
modification temporisée. La valeur par défaut est `"spring"`.

```ebi-signature
view.edit(text?: String, font?: Font, animation: EditAnimation = "morph"): Animation
code.patch(patch?: String, src?: String, animation: EditAnimation = "morph",
           file?: String, range?: CodeRange): Animation
selection.edit(code?: String, src?: String, animation: EditAnimation = "morph",
               file?: String): Animation
```

Utilisez `edit(text, font=...)` sur un élément `Text` ou `Code` pour remplacer son
contenu sur la timeline. Utilisez `edit(font=...)` pour changer la police tout en conservant le
texte actuel. Pour un texte piloté par un signal, liez la police à un signal afin de la modifier
dans le temps. Un élément `Code` applique la coloration syntaxique au texte de remplacement dans son langage
actuel. Utilisez `selection.edit(code=...)` pour remplacer une plage du code source, ou passez une
chaîne de diff unifié à `code.patch(patch=...)`. Les deux méthodes acceptent un
fichier de remplacement ou de correctif via `src=...` à la place du contenu en ligne.
Spécifiez `file` lorsque le diff contient des modifications pour plusieurs fichiers.

* `type` conserve le préfixe commun d’une séquence modifiée, efface jusqu’à la première différence, puis saisit le texte de remplacement.
* `morph` déplace le texte conservé et applique un fondu aux caractères qui apparaissent ou disparaissent.

`EditAnimation` vaut `"type" | "morph"`. Les méthodes temporisées acceptent un `Easing` tel que `"linear"` ou `"smooth"`.

## Sélectionner une plage

```ebi-signature
code.range(name?: String, level?: Number, line?: Number, end_line?: Number,
           column?: Number, character?: Number, length?: Number,
           regex?: String, occurrence?: Number, within?: CodeRange): CodeRange
code.ranges(name?: String, level?: Number, line?: Number, end_line?: Number,
            column?: Number, character?: Number, length?: Number,
            regex?: String, within?: CodeRange): List<CodeRange>
```

`range` attend un sélecteur et une correspondance unique. `ranges` renvoie toutes les correspondances,
éventuellement une liste vide ; `occurrence` n’est disponible que sur `range`.

| Sélecteur | Signification |
| --- | --- |
| `name="WorkQueue.push"` | Nom qualifié de déclaration ; un nom simple unique fonctionne également. |
| `level=2` | Profondeur syntaxique. |
| `line=24, end_line=28` | Intervalle de lignes dans le code source. |
| `line=24, column=8, length=5` | Texte à l’intérieur d’une ligne du code source. |
| `character=120, length=8` | Texte à un décalage de caractères global. |
| `regex="return [0-9]+", occurrence=2` | Une correspondance d’expression régulière ; utilisez des chaînes brutes pour les accolades d’expressions régulières. |
| `within=code.range(name="WorkQueue")` | Restreint un autre sélecteur à cet intervalle. |

Les lignes, colonnes, caractères et occurrences commencent à 1. Le sélecteur `end_line`
inclut cette ligne ; les bornes de fin des objets `CodeRange` renvoyés sont exclusives.
Les plages liées appartiennent à une seule vue ou révision. Effectuez une nouvelle requête après un correctif ; les chaînes
en ligne sont résolues au moment où leur animation est placée.

## Pliage et style

```ebi-demo-open
let alternate: "fade" | "morph" = "fade"
let view = <Code lang="python" width={86%} h-114 font_size={12pt}
    line_numbers={true} scope_indicators={true}
    x_align={Align.Center} y_align={Align.Center}>
    def total(x, y):
        result = x + y
        return result

    print(total(2, 3))
</Code>
let scope = view.range(name="total")
view
wait(500ms)
scope.fold(duration=300ms, ease="linear")
wait(400ms)
scope.unfold(duration=300ms, ease="linear")
wait(500ms)
scope.fold(animation=alternate, duration=300ms, ease="linear")
wait(400ms)
scope.unfold(animation=alternate, duration=300ms, ease="linear")
wait(500ms)
```

Les premiers pliage et dépliage utilisent `"collapse"` et `"expand"` par défaut. La hauteur
visible du corps varie à mesure que les lignes inférieures se déplacent. La seconde paire utilise `"fade"`
pour effectuer un fondu enchaîné entre les dispositions. Essayez `alternate = "morph"` pour déplacer le texte conservé et
appliquer un fondu aux parties modifiées.

```ebi-signature
selection.fold(animation: "collapse" | "morph" | "fade" = "collapse"): Animation
selection.unfold(animation: "expand" | "morph" | "fade" = "expand"): Animation
selection.select(): Animation
selection.scroll_to(align: "nearest" | "start" | "center" | "end" = "nearest"): Animation
selection.style(style: CodeStyle): Animation
code.select(ranges?: List<CodeRange>): Animation
code.style(spans?: List<CodeSpan>, theme?: CodeTheme,
           line_numbers?: Bool, scope_indicators?: Bool): Animation
```

Les replis affectent chaque portée indépendamment. Une sélection par ligne ou expression régulière cible la
portée englobante la plus interne. Les mêmes options d’animation fonctionnent avec
`code.fold(range=selection)` et `code.unfold(range=selection)`.

`CodeStyle` accepte le remplissage, l’arrière-plan, l’opacité, le gras, l’italique, le soulignement et
le barré ; `CodeTheme` applique des règles de capture nommées, et `CodeSpan` remplace
explicitement des plages du code source. Les dernières plages déclarées l’emportent. `code.select()` efface la sélection ;
`code.style(spans=[])` supprime les surcharges de plages.

Définissez `selection` sur `CodeTheme` pour contrôler la couleur et la transparence de la mise en surbrillance,
et `selection_radius` pour contrôler l’arrondi de ses coins. Utilisez
`code.style(theme=..., duration=...)` pour animer l’un ou l’autre changement pendant qu’une plage
est sélectionnée. Définissez `inactive_opacity=1` pour conserver le code environnant à pleine opacité.

Les numéros de ligne et les indicateurs de portée sont masqués par défaut. Animez-les avec
`code.style(line_numbers=true, scope_indicators=true)`. Les chevrons de portée pivotent
lors du pliage. Une propriété pilotée par un signal doit être modifiée via son entrée,
plutôt que par un second appel de style ou de correctif.

Langages inclus : Ebi, Python, Rust, JavaScript, TypeScript, TSX, C/C++, JSON,
Bash, TOML, YAML, SQL et texte brut. Le code invalide affiché reste visible
avec des diagnostics syntaxiques.
