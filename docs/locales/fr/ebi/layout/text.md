# Texte

`Text` affiche une typographie multiligne stylée qui s’intègre à la [mise en page Box](../layout.md) et prend en charge les modifications animées de contenu, les changements de police et les curseurs visibles.

```ebi-demo-open
let sample = """
First   line.
Second line with several words.
AnExtraordinarilyLongWord
""".trim()

mut mode: "normal" | "pre-wrap" | "nowrap" | "pre-line" = "normal"
mut breaking: "normal" | "anywhere" = "normal"
mut panel_width = 300pt
let heading = <Text font_size={20pt} fill="blue2" position={[0pt,-90pt]}>{mode} · {breaking}</Text>
let panel = <Box width={panel_width} height={145pt} p-16 rounded-lg bg-card_bg_dark
    white_space={mode} overflow_wrap={breaking} overflow-x-hidden
    x_align={Align.Center} y_align={Align.Center}>
    <Text font_size={18pt} text={sample} />
</Box>
panel
heading

let resize = <Animation flow="sequence">
    {animate(panel_width, to=185pt, duration=1.4s, ease="smootherstep")}
    {animate(panel_width, to=300pt, duration=1.4s, ease="smootherstep")}
</Animation>

<Animation>
    {resize.repeat(3)}
    <Animation flow="sequence">
        {wait(800ms)}
        {animate(mode, to="pre-wrap", duration=0s)}
        {wait(1.6s)}
        {animate(breaking, to="anywhere", duration=0s)}
        {wait(1.2s)}
        {animate(mode, to="nowrap", duration=0s)}
        {wait(1.3s)}
        {animate(mode, to="pre-line", duration=0s)}
        {wait(1.5s)}
        {animate(mode, to="normal", duration=0s)}
        {animate(breaking, to="normal", duration=0s)}
    </Animation>
</Animation>
```


## Retour à la ligne et espaces blancs

`Text` utilise `whitespace-normal` par défaut (tandis que [Code](../code.md) utilise `whitespace-pre`). Appliquez un utilitaire directement à `Text`, héritez-en d’un `Box` englobant ou liez `white_space={mode}` pour basculer dynamiquement :

| Utilitaire | Espaces et tabulations | Sauts de ligne explicites | Retour à la ligne au bord de la boîte |
| --- | --- | --- | --- |
| `whitespace-normal` | Fusionner | Fusionner | Oui |
| `whitespace-pre-wrap` | Conserver | Conserver | Oui |
| `whitespace-pre-line` | Fusionner | Conserver | Oui |
| `whitespace-nowrap` | Fusionner | Fusionner | Non |
| `whitespace-pre` | Conserver | Conserver | Non |

Ajoutez `wrap-anywhere` ou `wrap-break-word` (`overflow_wrap`) pour couper les longs jetons dépassant une largeur fixe, et `overflow-x-hidden` pour découper le débordement horizontal.

## Polices et graisses

- `Font(["Bricolage Grotesque", "sans-serif"])` définit une pile de repli ordonnée composée de polices installées, incluses ou distantes de Google Fonts, ou d’un chemin relatif vers un fichier de police. `Text` utilise `Font(["sans-serif"])` par défaut ; [Code](../code.md) utilise `Font(["monospace"])`.
- Définissez `font_size={24pt}` (ou `text-sm`, `text-base`, `text-lg`, `text-xl`, `title`) et `font_weight={650}` (`1` à `1000`, `400` par défaut ; les polices variables interpolent fluidement les graisses intermédiaires).
- Définissez `fill="light1"`, `text-blue2` ou un [dégradé linéaire](../graphics.md#linear-gradients).

## Édition de texte et curseurs

Utilisez `.edit(...)` pour remplacer la chaîne ou la police `Font` d’un élément `Text` sur la ligne de temps, et attachez des valeurs `TextCursor` pour afficher un ou plusieurs curseurs `(row, column)` indexés à partir de 1 :

```ebi-demo-open
let line = <Text font_size={28pt} font_weight={650} fill="light1"
    x_align={Align.Center} y_align={Align.Center}>Draft cut</Text>
line
wait(450ms)
line.edit("Draft timeline", animation="type", duration=650ms)
wait(450ms)
line.edit("Final timeline", animation="morph", duration=650ms)
wait(500ms)
```

```ebi-signature
text.edit(
    text?: String,
    font?: Font,
    animation: "morph" | "type" = "morph",
    duration: Duration = 0s,
    ease: Easing = "spring"
): Animation

TextCursor(
    row: Number,
    column: Number,
    shape: "bar" | "block" = "bar",
    color?: Color,
    width?: Length,
    radius?: Length
): TextCursor
```

- `"type"` conserve le préfixe commun, efface jusqu’à la première différence puis saisit les nouveaux caractères.
- `"morph"` déplace les caractères conservés vers leur nouvelle position tout en faisant apparaître ou disparaître en fondu les caractères ajoutés et supprimés.
- Appelez `line.edit(font=new_font)` sans `text` pour changer de police sur place (ou liez `font={sig_font}` lorsque le texte lui-même est piloté par un signal).
- Passez `cursors=[TextCursor(1, 1, shape="block", color=Color("#62a0ea66"))]` sur `Text` ou [Code](../code.md) (`"bar"` marque un point d’insertion ; `"block"` couvre la cellule du caractère).
