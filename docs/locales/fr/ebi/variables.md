# Variables

```ebi-demo-open
mut level = 0.25
let track_width = 252pt
sig bar_width = track_width * level
sig diameter = 32pt + 88pt * level
sig angle = 180deg * level

<Box flex-col items-center gap-12 x_align={Align.Center} y_align={Align.Center}>
    <Box width={track_width} h-120>
        <Box absolute width={diameter} height={diameter} rounded-full bg-green3
            position={[-25%, 0%]} x_align={Align.Center} y_align={Align.Center} />
        <Box absolute w-84 h-54 rounded-6 bg-orange2 rotation={angle}
            position={[25%, 0%]} x_align={Align.Center} y_align={Align.Center} />
    </Box>
    <Text font_size={36pt} font_weight={650} fill="light1">{level:.0%}</Text>
    <Box width={track_width} h-8 rounded-full bg-dark3>
        <Box absolute width={bar_width} h-full rounded-full bg-blue3
            x_align={Align.Start} y_align={Align.Center} />
    </Box>
</Box>

animate(level, to=0.9, duration=1.4s, ease="smootherstep")
animate(level, to=0.25, duration=1.4s, ease="smootherstep")
```


## Liaisons et réactivité

Ebi propose trois formes de liaison :

- `let` capture un instantané immuable d’une valeur à l’instant présent.
- `mut` crée une entrée mutable que vous pouvez réassigner ou piloter avec `animate(...)`.
- `sig` définit un signal réactif dérivé d’autres entrées qui se met à jour automatiquement dès que ces entrées changent.

Les noms standards sont protégés et le masquage (*shadowing*) d’une liaison englobante provoque une erreur.

Les attributs d’éléments conservent des expressions dynamiques. Utilisez `let saved = level` lorsque vous avez besoin d’un instantané plutôt que d’une dépendance dynamique. Les expressions de signaux doivent être pures et deux animations ne peuvent pas écrire simultanément dans la même entrée `mut`.

Pour passer et renvoyer des signaux dynamiques dans des fonctions, voir [Paramètres et retours de signaux](functions.md#signal-parameters-and-returns).
Pour l’animation de signaux par images clés, voir [Courbes](types/curves.md).

## Entrées réfléchies

`reflect(default, key=..., label=...)` expose une entrée typée à l’exécution dans la portée du module afin que les valeurs puissent être ajustées dans l’inspecteur de Shrimply, dans l’espace de test du navigateur ou via l’[interface CLI](cli.md#reflected-input-overrides) :

```ebi-demo
let title = reflect("Opening titles")
let accent = reflect(Color("blue3"), key="palette.accent", label="Accent Color")
let max_lines: Option<Number> = reflect(None)
let opacity: Percent<0%, 100%, 5%> = reflect(50%)
let style = { fill=reflect(Color("light1")), radius=reflect(12pt) }
{title=title, colors=[accent, style.fill], max_lines=max_lines, opacity=opacity, style=style}
```


### Types numériques et d’unités bornés

`Percent<0%, 100%, 5%>` déclare un minimum inclusif, un maximum inclusif et un pas de contrôle dans l’inspecteur, dans cet ordre. Les trois arguments utilisent l’unité du type de base — par exemple `Number<0.25, 3, 0.05>` pour la vitesse de lecture ou `Duration<0s, 2s, 50ms>` pour un délai. Une valeur explicite telle que `53%` reste valide dans les bornes, et Ebi vérifie les bornes à la fois sur les valeurs par défaut et sur les surcharges.

Nommez n’importe lequel des arguments pour les définir indépendamment. Par exemple, `Length<step=1pt>` laisse la longueur non bornée et donne à son contrôle dans l’inspecteur un incrément de 1 pt. `Length<12pt, step=1pt>` définit également un minimum. Les bornes et incréments omis utilisent les réglages du type de base.

### Règles de réflexion

- Les clés par défaut sont de la forme `relative/file.ebi::variable_name` (suivies des chemins de champs imbriqués tels que `style.fill`). Définissez explicitement `key="..."` pour conserver la stabilité des surcharges enregistrées en cas de renommage de variable ; les clés en double échouent.
- `reflect` doit s’exécuter une seule fois dans la portée du module, en dehors des fonctions auxiliaires, des boucles et des branches. Dans une déclaration `sig`, il doit constituer l’intégralité de l’initialiseur ; placez les calculs dans un signal distinct.

### Partager des valeurs entre clips

Dans Shrimply, `let gain = reflect(100)` donne au clip une constante modifiable. Utilisez `sig level = reflect(0.25)` lorsque l’entrée doit aussi accepter une connexion. La valeur par défaut fournit la valeur locale jusqu’à ce que vous la remplaciez ou connectiez une source.

Préfixez un `let` ou un `sig` de premier niveau avec `export` pour proposer sa valeur aux autres clips. Par exemple, cette scène exporte un nombre évolutif et une couleur modifiable.

```ebi
export let accent = reflect(Color("red"))
mut progress = 0
export sig wave = progress * 0.5
<Box w-100 h-100 fill={accent} opacity={wave}/>
animate(progress, to=1, duration=2s)
```

Dans l’inspecteur **Signals** du clip récepteur, sélectionnez une exportation compatible dans le menu **source** de l’entrée. Le menu répertorie les scènes et les [expressions de propriété](expressions.md) de la même séquence et exclut les connexions qui créeraient un cycle. Shrimply échantillonne la source au temps actuel de la séquence en utilisant l’horloge propre du clip source. Choisissez **Local** pour déconnecter et retrouver votre valeur locale. Une exportation manquante apparaît comme **Unavailable** jusqu’à ce que vous déconnectiez ou choisissiez un remplacement.
