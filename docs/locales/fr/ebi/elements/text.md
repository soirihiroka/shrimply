# Texte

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

Le panneau ne cesse de se rétrécir et de s’élargir à mesure que les règles de retour à la ligne changent. Observez les espaces après *First*, le saut de ligne avant *Second* et l’endroit où le mot long est coupé.

Les triples guillemets conservent les sauts de ligne et les espaces. Appelez `.trim()` pour supprimer les espaces blancs aux deux extrémités de la chaîne. Utilisez `r"""` lorsque vous souhaitez que les accolades soient traitées comme du texte littéral.

## Choisir une règle de retour à la ligne

`Text` démarre avec `whitespace-normal`. Appliquez une classe utilitaire au texte ou à son `Box` parent, ou liez `white_space={mode}` pour modifier la règle au cours d’une animation.

| Utilitaire | Espaces et tabulations | Sauts de ligne explicites | Retour à la ligne au bord de la boîte |
| --- | --- | --- | --- |
| `whitespace-normal` | Fusionner | Fusionner | Oui |
| `whitespace-pre-wrap` | Conserver | Conserver | Oui |
| `whitespace-pre-line` | Fusionner | Conserver | Oui |
| `whitespace-nowrap` | Fusionner | Fusionner | Non |
| `whitespace-pre` | Conserver | Conserver | Non |

Utilisez `wrap-anywhere` ou `wrap-break-word` pour couper un mot long qui dépasserait d’une largeur fixe. Pour rogner le débordement, utilisez `overflow-x-hidden`. [Code](../code.md) utilise `whitespace-pre` par défaut et conserve les numéros de ligne source lorsqu’une ligne passe à la ligne suivante.

## Choisir une police

Définissez `font_size={24pt}` et `font={Font(["sans-serif"])}` pour sélectionner une famille et une taille de police.

Définissez `font_weight={650}` pour un texte plus gras. La graisse varie de 1 à 1000 et vaut 400 par défaut. Les polices variables peuvent utiliser des graisses intermédiaires entre leurs styles nommés.
