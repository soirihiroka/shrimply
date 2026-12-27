# Importation

Sur ordinateur, sélectionnez **Ouvrir un projet**, choisissez un fichier de projet ou de timeline provenant d’un autre logiciel de montage vidéo, puis choisissez où enregistrer le projet `.shrimp` converti. Vérifiez les éventuels avertissements de conversion et comparez la timeline au montage original avant de continuer.

## Formats de projet et de timeline pris en charge

| Éditeur ou format | Fichiers acceptés |
| --- | --- |
| [Adobe Premiere Pro](import/premiere.md) | `.prproj`, Final Cut Pro 7 XML (`.xml`) |
| [Final Cut Pro](import/final-cut-pro.md) | `.fcpxml`, `.fcpxmld` (`Info.fcpxml`), Final Cut Pro 7 XML (`.xml`) |
| [DaVinci Resolve](import/davinci-resolve.md) | `.drp`, `.drt`, `.otio`, `.fcpxml`, `.xml` |
| [VEGAS Pro](import/vegas.md) | `.veg` |
| [Kdenlive](import/kdenlive.md) | `.kdenlive` |
| [OpenTimelineIO](import/otio.md) | `.otio` |

Si votre sélecteur de fichiers ouvre un paquet `.fcpxmld` comme un dossier, sélectionnez `Info.fcpxml` à l’intérieur.

## Gestion des médias lors de l’importation

Conservez les médias référencés aux chemins enregistrés dans la timeline source (ou dans les mêmes dossiers relatifs lorsque vous déplacez un projet entre machines). À l’enregistrement, Shrimply copie les flux de chaque source MKV ou WebM une seule fois à côté du projet, sans réencodage. Il utilise MP4 si possible et MKV pour VP8 et les autres formats qui l’exigent. Vous pouvez réassocier les médias manquants plus tard.

Pour effectuer le rendu d’une timeline importée depuis le terminal, ouvrez-la et enregistrez-la d’abord au format `.shrimp` dans l’éditeur ; voir [CLI](cli.md#render-a-project).
