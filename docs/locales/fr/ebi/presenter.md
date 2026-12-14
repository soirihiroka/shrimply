# Ebi Presenter

Ouvrez directement une présentation 2D finie avec `ebi-presenter deck.ebi`.

* La lecture démarre à l’ouverture et se met en pause au premier arrêt `page()`.
* <kbd>Droite</kbd>, <kbd>Page suivante</kbd> ou <kbd>Espace</kbd> avance jusqu’à l’arrêt suivant.
* <kbd>Gauche</kbd> ou <kbd>Page précédente</kbd> revient à l’arrêt précédent (ou retourne au
  dernier arrêt atteint pendant une transition).
* <kbd>F11</kbd> bascule le mode plein écran ; <kbd>Échap</kbd> quitte le plein écran.

Placez `page()` dans la séquence d’animation externe partout où la lecture doit
se mettre en pause. Le présentateur s’arrête également à la fin de toute animation après le dernier
`page()`. Le rendu Ebi ordinaire traite `page()` comme étant de durée nulle. Utilisez
`wait(duration)` pour les pauses minutées. Les calques persistent d’une page à l’autre : masquez ou
animez la sortie des éléments précédents lors de l’avancement.

```ebi
let first = <Text font_size={64pt}>First page</Text>
first
page()
first.shift([-120%, 0%], duration=0s)
let second = <Text font_size={64pt}>Second page</Text>
second
page()
second.shift([-120%, 0%], duration=300ms)
let third = <Text font_size={64pt}>Third page</Text>
third
page()
```

## Archives de version

Les étiquettes commençant par `ebi-presenter-v` publient des archives de version sur GitHub
Releases :

* **Linux (x86_64)** cible Ubuntu 26.04 avec Vulkan et Wayland ou X11.
* **macOS (Apple Silicon)** : inclut des bibliothèques natives dans `lib/` ; conservez ce
  répertoire à côté de l’exécutable.
