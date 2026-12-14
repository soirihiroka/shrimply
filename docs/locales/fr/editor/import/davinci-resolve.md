# DaVinci Resolve

Ouvrez un projet DaVinci Resolve (`.drp`, exporté depuis le Gestionnaire de projets) ou
une timeline (`.drt`, exportée depuis la timeline sélectionnée). Pour les autres exports de
timeline depuis Resolve, Shrimply accepte également
[OpenTimelineIO](otio.md) (`.otio`),
[Final Cut Pro XML](final-cut-pro.md) (`.fcpxml`) et
[l’ancien format Final Cut Pro 7 XML](premiere.md) (`.xml`). Consultez
[Importer](../import.md#media-handling-on-import) pour la gestion des fichiers MKV et WebM.

Seules les lignes **Pris en charge** et **Approximatif** ci-dessous sont converties ; tout
le reste est omis.

| Fonctionnalité DaVinci Resolve | État | Résultat |
| --- | --- | --- |
| Sélection de la timeline | Approximatif | Utilise la timeline active lorsqu’elle est identifiée, ou la première timeline sinon. Exportez des fichiers `.drt` individuels pour importer d’autres timelines. |
| Nom du projet, fréquence d’images et taille du canevas | Pris en charge | Repris depuis la timeline (le nom du projet se rabat sur le nom du projet Resolve). |
| Pistes vidéo et audio | Pris en charge | Importées dans l’ordre. |
| Indicateurs de piste (visibilité, muet, verrouillage, routage) | Non importé | Omis. |
| Clips, points de coupe, espaces et rognages source | Pris en charge | Les positions relatives au début de la timeline, les rognages source, l’index de flux et la fréquence d’images du média sont conservés. |
| Clips superposés | Approximatif | Déplacés sur des pistes adjacentes. |
| Références média basées sur des fichiers | Pris en charge | Les chemins locaux sont résolus et les fichiers hors ligne conservent leur chemin pour la reconnexion. Les clips sans source fichier sont ignorés. |
| Clips composés et timelines imbriquées | Approximatif | Deviennent des séquences repliées. Les timelines imbriquées ayant une fréquence d’images ou une taille de canevas différente sont conformées au projet englobant ; les clips plus courts qu’une image de sortie après conformation sont ignorés. |
| Changements de vitesse et recalage temporel | Non importé | Omis ; les clips sont lus à vitesse normale. |
| Transitions et éléments de timeline autres que les clips | Non importé | Omis. |
| Effets, titres et compositions Fusion, et étalonnages | Non importé | Omis. |
| Sous-titres | Non importé | Omis. |
| Marqueurs de clip | Non importé | Omis. |
| Effets audio et routage Fairlight | Non importé | Omis. |
