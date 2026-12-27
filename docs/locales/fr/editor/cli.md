# CLI

Sur ordinateur, sélectionnez **Installer** dans **Paramètres → Intégrations → Ligne de commande** pour ajouter `shrimply` et `ebi` à votre `PATH` (rouvrez ensuite votre terminal). Le lien `ebi` exécute la [CLI d’Ebi](../ebi/cli.md) via le même exécutable.

## Trouver une commande

```console
$ shrimply --help
$ shrimply cli search "trim a clip"
$ shrimply clips trim --help
$ shrimply schema clips trim
```

Utilisez `--project PATH` pour sélectionner un projet et `--dry-run` pour prévisualiser les modifications prises en charge.

## Projets et sessions actives

```console
$ shrimply project list --server http://localhost:27486 --query "Demo"
$ shrimply project sessions list
```

Les deux commandes renvoient un `target` que vous pouvez passer à `--project` ou définir via `SHRIMPLY_PROJECT` (un chemin `.shrimp` local ou `SERVER_URL#PROJECT_UUID`). Définissez `SHRIMPLY_CLIP` sur un UUID de clip issu de `clips list` pour éviter de répéter la cible du clip. Les options explicites remplacent les valeurs par défaut des variables d’environnement.

```console
$ export SHRIMPLY_PROJECT='http://localhost:27486#PROJECT_UUID'
$ export SHRIMPLY_CLIP='CLIP_UUID'
$ shrimply clips get
```

## Effectuer le rendu d’un projet

Effectuez le rendu d’un projet `.shrimp` sans ouvrir l’éditeur (si une session active existe, le rendu utilise son instantané actuel) :

```console
$ shrimply render --project project.shrimp -o video.mp4
$ shrimply render --help
```

Importez d’abord les [timelines externes](interchange.md) et enregistrez-les au format `.shrimp` dans l’éditeur. Les sources Blender et Manim doivent déjà être approuvées dans **Paramètres → Sources de confiance**.

## Mesurer les performances de lecture

- `shrimply player performance --project project.shrimp` lit les temps moyens glissants, P95 et P99 (en nanosecondes) depuis une session d’éditeur ouverte.
- `shrimply player benchmark --project project.shrimp --frames 120` exécute des passes à froid et à chaud sans interface graphique sur le processus d’aperçu natif et rapporte le débit, les latences et le profilage par étape.
