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

Les deux commandes renvoient une cible `target` que vous pouvez passer à `--project` ou définir via `SHRIMPLY_PROJECT` (un chemin local `.shrimplydb` ou `SERVER_URL#PROJECT_UUID`). Définissez `SHRIMPLY_CLIP` sur l'UUID d'un clip issu de `clips list` pour éviter de répéter la cible du clip. Les options explicites remplacent les valeurs par défaut de l'environnement.

```console
$ export SHRIMPLY_PROJECT='http://localhost:27486#PROJECT_UUID'
$ export SHRIMPLY_CLIP='CLIP_UUID'
$ shrimply clips get
```

Pour un nouveau projet sur ordinateur, choisissez un chemin de base de données inutilisé. Ouvrez un instantané `.shrimp` existant pour en importer une nouvelle copie. Omettez `--destination` pour utiliser un nom de fichier inutilisé à côté de l'instantané.

```console
$ shrimply --project demo.shrimplydb project create --name Demo
$ shrimply --project demo.shrimplydb project export --destination demo.shrimp
$ shrimply --project demo.shrimp project open --destination review.shrimplydb
$ shrimply --project review.shrimplydb project history list --grouped
$ shrimply --project review.shrimplydb project history checkout --revision 0
```

Utilisez la cible `target` renvoyée comme prochain argument `--project` pour modifier cette extraction. Un chemin de base de données seul suit la branche par défaut. Les projets locaux et partagés utilisent les mêmes [commandes d'historique](../servers/project-server.md#cli-version-history).

## Effectuer le rendu d’un projet

Effectuez le rendu d'un projet `.shrimplydb` sans ouvrir l'éditeur (si une session active existe, le rendu utilise son instantané actuel) :

```console
$ shrimply render --project project.shrimplydb -o video.mp4
$ shrimply render --help
```

Importez d'abord les [timelines externes](interchange.md) et enregistrez-les au format `.shrimplydb` dans l'éditeur. Les sources Blender et Manim doivent déjà être approuvées dans **Paramètres → Sources fiables**.

## Mesurer les performances de lecture

- `shrimply player performance --project project.shrimplydb` lit les temps moyens glissants/P95/P99 (en nanosecondes) d'une session d'éditeur ouverte.
- `shrimply player benchmark --project project.shrimplydb --frames 120` mesure uniquement le worker d'aperçu. La commande indique le débit, les latences et le profilage par étape. Ajoutez `--replays 1` pour une première lecture suivie d'une répétition à la cadence d'images du projet avant les passes de débit. Utilisez `--preview-extent '[1280,720]'` pour définir les dimensions d'aperçu du worker.
- `shrimply player benchmark --project project.shrimplydb --editor --frames 120 --replays 1` ouvre une fenêtre d'éditeur distincte, lit deux fois les 120 premières images, puis ferme la fenêtre et affiche le résultat. L'éditeur utilise sa taille d'aperçu réelle.

Les deux modes de benchmark lisent le projet enregistré. Utilisez `--dry-run` pour valider la requête sans lancer la lecture et `--if-revision REVISION` pour exiger une révision de contenu spécifique.

Gardez la fenêtre de benchmark visible et ne modifiez ni le transport ni la taille de la fenêtre. Le mode éditeur nécessite une base de données locale ou un projet partagé. L'éditeur lit le projet avec ses paramètres habituels d'audio, de timeline et d'aperçu. Une exécution indique les dimensions d'aperçu demandées en pixels ainsi que les dimensions de texture de chaque image présentée. Un rendu d'aperçu non borné a une étendue nulle.

Chaque entrée dans `presentations` correspond à une image planifiée du projet. Elle enregistre les temps de requête, de fin du worker et de présentation à la fenêtre par rapport au début de la lecture. La présentation signifie que l'éditeur a soumis le tampon de fenêtre au compositeur. Cela ne mesure pas le balayage physique de l'écran.

- `latency_ns` mesure le délai entre la limite d'image planifiée sur l'horloge de lecture et la présentation, avec la durée réelle de la requête comme borne inférieure.
- `missed_frames` inclut les images en retard, ignorées et non présentées. `max_consecutive_misses` indique la plus longue série consécutive.
- `p95_ns` classe l'ensemble de la passe. Une présentation manquante est classée après chaque latence mesurée. Si cela place le 95e centile parmi les images manquantes, le résultat est nul.
- `p95_delivery_interval_ns` mesure les écarts entre les images présentées successives. Les lignes de minutage dans `profile` ne couvrent que les échantillons les plus récents.
