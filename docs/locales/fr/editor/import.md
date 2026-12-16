# Importation

Sur ordinateur, sélectionnez **Ouvrir un projet** et choisissez un fichier de projet ou de timeline, puis choisissez l’emplacement où enregistrer le projet `.shrimp` converti. Vérifiez les avertissements d’importation et comparez le montage converti avec l’original avant de continuer.

## Formats de projet pris en charge

| Éditeur ou format | Fichiers |
| --- | --- |
| [Kdenlive](import/kdenlive.md) | `.kdenlive` |
| [OpenTimelineIO](import/otio.md) | `.otio` |
| [Adobe Premiere Pro](import/premiere.md) | `.prproj`, Final Cut Pro 7 XML (`.xml`) |
| [Final Cut Pro](import/final-cut-pro.md) | `.fcpxml`, `.fcpxmld` (`Info.fcpxml`), Final Cut Pro 7 XML (`.xml`) |
| [DaVinci Resolve](import/davinci-resolve.md) | `.drp`, `.drt`, `.otio`, `.fcpxml`, `.xml` |
| Sony / MAGIX VEGAS Pro | `.veg` |

Si le sélecteur de fichiers affiche un paquet `.fcpxmld` sous forme de dossier, ouvrez `Info.fcpxml` à l’intérieur.

## Gestion des médias lors de l’importation

Conservez les médias référencés accessibles aux chemins indiqués dans la timeline source. L’enregistrement du projet importé écrit les médias MKV et WebM remuxés au format MP4 à côté du nouveau fichier `.shrimp`. Les clips partageant une même source partagent un seul fichier MP4. Reliez les fichiers MKV ou WebM manquants avant l’importation. Les autres fichiers manquants restent liés afin de pouvoir être reliés dans Shrimply.

Pour effectuer le rendu d’une timeline importée depuis le terminal, ouvrez-la et enregistrez-la d’abord au format `.shrimp` dans l’éditeur. Voir [CLI](cli.md#render-a-project).

## VEGAS Pro

Ouvrez le fichier `.veg` original en conservant les chemins relatifs des médias. Shrimply importe les pistes, les coupes, les points d’entrée et de sortie et les groupes. Les marqueurs deviennent des commentaires. Vérifiez la vitesse et les fondus. Avant l’importation, faites un rendu des titres, médias générés, projets imbriqués et effets à conserver.
