# Presenter

L’aperçu web d’Ebi ouvre automatiquement les animations de durée finie qui contiennent des pauses `page()` en mode présentation. Utilisez les flèches pour changer de page et l’icône à quatre coins pour activer ou quitter le plein écran.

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

```ebi-scene
scenes/presenter.ebi
```

Depuis la CLI, effectuez le rendu d'une seule diapositive avec `ebi render deck.ebi --page 1 --output slide.png`, ou exportez toutes les pages en une seule passe avec `ebi pages deck.ebi --output slides/`.
