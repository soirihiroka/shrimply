# Manim

Shrimply peut placer une scène [3b1b Manim](https://github.com/3b1b/manim) sur la timeline. La scène est rendue à la taille du canevas et à la fréquence d’images du projet, avec un arrière-plan transparent.

Les fichiers Manim nécessitent une approbation avant d’être exécutés. Consultez [Approbation des sources](../integrations.md#source-trust).

Les scènes Manim fonctionnent uniquement dans les projets locaux sur ordinateur et ne sont pas compatibles avec les projets partagés [Project Server](../../servers/project-server.md) ni avec l'[éditeur web](../web.md). Comme Manim exécute directement du code Python sur des fichiers locaux et peut importer des modules frères ou des ressources externes, effectuez le rendu des scènes Manim en fichiers média avant de les ajouter à un projet partagé.

## Créer une scène

Shrimply utilise une version figée de ManimGL. Sous Windows et Flatpak, la première fois que vous ouvrez une scène Manim, Shrimply télécharge l’environnement Manim et le met en cache pour une utilisation hors ligne. Windows utilise `uv` depuis la variable d’environnement `UV` ou votre `PATH` lorsqu’il est disponible. Sinon, Shrimply télécharge et vérifie `uv.exe` et le conserve dans `%LOCALAPPDATA%\Shrimply\uv`.

Les fichiers de scène importent `manimlib` et définissent au moins une sous-classe de `Scene`.

```python
from manimlib import *


class HelloShrimply(Scene):
    def construct(self):
        square = Square()
        circle = Circle()
        circle.set_fill(BLUE, opacity=0.5)

        self.play(ShowCreation(square))
        self.wait()
        self.play(ReplacementTransform(square, circle))
        self.wait()
```

Les appels `play` et `wait` de la scène déterminent sa durée. Shrimply met à jour l’élément de la timeline à cette durée une fois la scène chargée. Une scène sans appel `play` ni `wait` devient une seule image fixe.

## Importer et modifier une scène

Importez le fichier `.py` sur une piste vidéo avec **Importer un média…**, ou faites-le glisser sur la timeline. Sélectionnez l’élément pour ouvrir ses contrôles Manim dans l’inspecteur.

Si le fichier définit plusieurs classes de scène, choisissez-en une avec le contrôle **Scène**. Le changement de scène efface les valeurs de paramètres de la scène précédemment sélectionnée. L’option **Anticrénelage** lisse les bords et prend plus de temps.

Après avoir modifié le code source Python, cliquez sur le bouton d’actualisation dans l’inspecteur Manim pour reconstruire la scène et actualiser sa liste de scènes et ses paramètres. Les erreurs Python s’affichent dans le même inspecteur.

## Exposer des paramètres dans l’inspecteur

`shrimply_manim` transforme des valeurs Python en contrôles d’inspecteur. Chaque appel renvoie la valeur définie dans Shrimply, ou la valeur par défaut si elle n’a pas été définie. Shrimply fournit `shrimply_manim` lors du chargement de la scène. Il ne fait pas partie de Manim en amont.

Appelez les fonctions dans `construct` afin que chaque scène n’expose que ses propres contrôles :

```python
from fractions import Fraction

from manimlib import *
from shrimply_manim import use_color, use_fraction, use_float, use_option


class ReflectedScene(Scene):
    def construct(self):
        radius = use_float(
            1.0,
            min=0.25,
            max=3.0,
            step=0.25,
            key="radius",
            label="Radius",
        )
        color = use_color("blue3", key="color", label="Color")
        entrance = use_option(
            ["Draw", "Fade"],
            key="entrance",
            label="Entrance",
        )
        hold = use_fraction(
            Fraction(1, 2),
            key="hold",
            label="Hold time",
        )

        circle = Circle(radius=radius)
        circle.set_fill(color, opacity=0.5)
        if entrance == "Draw":
            self.play(ShowCreation(circle))
        else:
            self.play(FadeIn(circle))
        self.wait(hold)
```

### Contrôles disponibles

| Fonction | Contrôle dans l’inspecteur | Options utiles |
| --- | --- | --- |
| `use_int(default=0)` | Champ entier | `min`, `max` et `step` positif |
| `use_float(default=0.0)` | Champ décimal | `min`, `max` et `step` positif |
| `use_fraction(default=Fraction(0))` | Champ décimal exact | À utiliser pour les durées et les autres valeurs qui doivent rester exactes |
| `use_color(default="blue3")` | Sélecteur de couleur | Une valeur `#RRGGBB` ou une couleur Adwaita de `blue1` à `blue5`, et de même pour green, yellow, orange, red, purple, brown, light et dark |
| `use_option(options, default=None)` | Menu de choix | Une séquence non vide de chaînes uniques ; la première est la valeur par défaut lorsque `default` est omis |
| `use_bool(default=False)` | Interrupteur | `True` ou `False` |
| `use_string(default="")` | Champ de texte sur une ligne | N’importe quelle chaîne de caractères |

Chaque fonction accepte également les arguments nommés uniquement `key` et `label`. `label` est le nom affiché dans l’inspecteur. `key` est l’identifiant stable utilisé pour enregistrer la valeur dans le projet.

### Règles pour les paramètres

* Donnez à chaque paramètre une `key` explicite et unique. Une clé générée suit l’ordre des appels ; ajouter ou déplacer un paramètre peut donc associer une valeur enregistrée au mauvais contrôle.
* Gardez les appels inconditionnels et dans un ordre stable, afin que l’inspecteur reste cohérent lorsqu’un autre paramètre change.
* Considérez le type d’une clé comme fixe. Si le type change, choisissez une nouvelle clé ou réinitialisez le paramètre dans l’inspecteur.
* Un paramètre au niveau du module, y compris dans un module voisin importé par la scène, apparaît sur chaque scène du fichier. Les valeurs propres à une scène doivent rester dans `construct`.
