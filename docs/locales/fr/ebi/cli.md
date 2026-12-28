# CLI

L’[installateur CLI de bureau](../editor/cli.md) ajoute à la fois `ebi` et
`shrimply`. Exécutez les outils Ebi directement avec `ebi` ou via `shrimply ebi`.
Le binaire autonome `ebi` prend également en charge ces outils.

```console
$ shrimply ebi check scene.ebi
$ shrimply ebi watch scene.ebi --output preview.png
$ shrimply ebi render scene.ebi --time 500ms --output frame.png
$ shrimply ebi render deck.ebi --page 2 --output slide-02.png
$ shrimply ebi pages deck.ebi --output slides/
$ shrimply ebi video scene.ebi --output animation.mp4
```

## Scripts et sessions interactives

`ebi run FILE` affiche la valeur de l’expression finale ou d’un `return`
explicite. Une entrée sans résultat affiche `()`. Utilisez `ebi run -` pour l’entrée
standard, ou `--json` pour un résultat structuré.

```console
$ printf 'let price = 12\nprice * 3\n' | ebi run -
36
$ ebi repl
```

À l’invite Ebi, saisissez des expressions ou définissez des fonctions.

```ebi-repl
> let price = 12
> fn triple(value: Number): Number {
...     return value * 3
... }
> triple(price)
36
```

Dans le REPL, appuyez sur Tab pour compléter les noms Ebi, les membres et les arguments nommés.
Utilisez les touches fléchées pour éditer la ligne ou rappeler l’historique de la session. Les blocs et
appels ouverts se poursuivent à l’invite `...`. Ctrl-C efface la saisie en cours, `.reset`
efface les définitions de la session et Ctrl-D ou `.exit` ferme la session.
Les imports et les ressources sont résolus depuis le répertoire courant pour stdin et le REPL,
et depuis le répertoire du script pour `ebi run FILE`. Les deux sous-commandes fonctionnent également
sous `shrimply ebi`.

## Sous-commandes

* `lint` : analyse et vérifie les types du fichier d’entrée et de ses imports, en signalant
  les avertissements statiques de performances sans charger les ressources de données ni construire d’images.
* `check` : évalue entièrement les valeurs, valide les contrats visuels et force
  les vérifications de géométrie natives.
* `fmt FILE` : affiche le code source formaté canoniquement sans l’évaluer. Utilisez
  `--check` pour quitter avec le code 1 si des modifications sont nécessaires, `--write` pour mettre à jour sur place
  de manière atomique, ou `-` pour l’entrée standard. Options de mise en forme : `--indent-width 2`,
  `--line-width 80`, `--tabs`. Combinez `lint`/`check --check-format`
  avec `--deny-warnings` pour imposer le formatage (code `F101`).
* `duration` : calcule la durée exacte de la chronologie sans effectuer de rendu. Signale
  `forever` (avec le préfixe fini) pour les animations explicitement indéfinies.
* `inspect` : exporte au format JSON les dépendances sources, les entrées reflétées, les types
  et symboles résolus, la disposition temporelle, les preuves de vérification et les diagnostics.
* `render` / `pages` / `video` / `watch` : effectuez le rendu d'une seule image (`--time`, `--frame` ou `--page` indexé à partir de 1), effectuez le rendu de chaque page de présentation dans un répertoire de sortie (`pages --output DIR`), exportez une vidéo MP4 H.264 ou surveillez les modifications du système de fichiers pour relancer automatiquement le rendu. L'exportation vidéo nécessite une durée finie `--duration` pour les scènes indéfinies.
* `profile` : mesure la préparation ainsi que les passes d’images à froid et à chaud sans
  rastériser ni encoder de PNG.

L’installation de bureau envoie les images GPU vers l’encodeur H.264 de la plateforme
avec `ebi video` ou `shrimply ebi video`. L’exécutable autonome compilé séparément
accepte `--ffmpeg PATH` et diffuse le flux RGBA vers
l’exécutable FFmpeg sélectionné.

## Surcharges d’entrées reflétées

Passez des valeurs JSON typées aux entrées `reflect(...)` avec `--set`. Enregistrez cet exemple sous le nom `scene.ebi`.

```ebi
let seconds = reflect(2)
wait(seconds * 1s)
```

```console
$ shrimply ebi check scene.ebi --set scene.ebi::seconds=4
```

## Valeurs par défaut, options et codes de sortie

* Valeurs par défaut : `1920×1080`, `30` FPS et `96` DPI (remplaçables avec
  `--width`, `--height`, `--fps`, `--dpi`).
* `--progress` émet une progression JSON locale à chaque phase sur stderr sans modifier
  stdout.
* `--warn-operations N` et `--warn-prepare-ms N` ajustent les seuils d’avertissement
  (et non les limites d’exécution).
* Code de sortie : `0` en cas de succès, `1` pour les erreurs de validation/évaluation ou
  les avertissements rejetés par `--deny-warnings`, `2` pour des arguments invalides.
