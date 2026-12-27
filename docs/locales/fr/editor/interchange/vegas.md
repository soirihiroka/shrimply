# VEGAS Pro

Shrimply importe les projets Sony et MAGIX VEGAS Pro (`.veg`) accompagnés de
leurs médias source. Si vous avez déplacé le projet depuis Windows, conservez
les fichiers multimédias dans les mêmes dossiers relatifs au fichier `.veg`.
Consultez [Échange de timelines](../interchange.md#media-handling) pour la
gestion des chemins de médias et des fichiers MKV/WebM.

## Importation

Seules les lignes **Pris en charge** et **Approximatif** ci-dessous sont
converties ; tout le reste est omis. Un projet doit contenir au moins un
événement lié à un fichier pris en charge pour pouvoir être converti.

| Fonctionnalité VEGAS Pro | Statut | Résultat |
| --- | --- | --- |
| Taille du canevas et fréquence d’images | Pris en charge | Récupérées depuis les paramètres du projet VEGAS ; les limites d’événements s’alignent sur la grille d’images du projet. |
| Pistes vidéo et audio | Pris en charge | L’ordre des pistes et l’état muet des pistes sont conservés. |
| Événements qui se chevauchent sur une même piste | Approximatif | Placés sur des pistes adjacentes. |
| Événements vidéo, audio et d’images fixes liés à des fichiers | Pris en charge | Les coupes, rognages, prises actives et groupes d’événements sont conservés ; les canaux surround groupés partagent un seul plan audio. |
| Vitesse de lecture et sous-clips inversés | Approximatif | Convertis ; vérifiez les limites des sous-clips accélérés, ralentis ou inversés par rapport à la timeline d’origine. |
| Opacité d’événement, gain et fondus de bord | Approximatif | Convertis ; vérifiez les niveaux et les courbes de fondu par rapport au mixage d’origine. |
| Marqueurs et régions | Approximatif | Deviennent des commentaires sur la timeline conservant le texte et la plage. |
| Titres, médias générés et projets `.veg` imbriqués | Non importé | Ignorés ; effectuez leur rendu en fichiers multimédias dans VEGAS avant la conversion. |
| Panoramique/recadrage, mouvement de piste, effets, boucles, enveloppes et routage de mixage | Non importé | Omis ; effectuez dans VEGAS le rendu des événements riches en effets avant la conversion. |

## Exportation

Shrimply n’exporte pas de projets `.veg` natifs. Pour importer une timeline
Shrimply dans VEGAS Pro, exportez en [Final Cut Pro 7 XML](premiere.md)
(`.xml`) ou en [CMX 3600 EDL](edl.md) (`.edl`), ou effectuez le rendu de
médias intermédiaires via [Exportation](../export.md).
