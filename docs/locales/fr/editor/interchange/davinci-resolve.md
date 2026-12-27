# DaVinci Resolve

Shrimply importe les projets DaVinci Resolve natifs (`.drp`, exportés depuis
le Gestionnaire de projets) et les timelines (`.drt`, exportées depuis la
timeline sélectionnée). Pour une meilleure fidélité des effets, des marqueurs
et des vitesses — ou pour réexporter vos montages vers DaVinci Resolve —
utilisez [OpenTimelineIO](otio.md) (`.otio`),
[Final Cut Pro XML](final-cut-pro.md) (`.fcpxml`),
[Final Cut Pro 7 XML](premiere.md) (`.xml`) ou
[CMX 3600 EDL](edl.md) (`.edl`). Consultez
[Échange de timelines](../interchange.md#media-handling) pour la gestion des
chemins de médias et des fichiers MKV/WebM.

## Importation (`.drp` / `.drt`)

Seules les lignes **Pris en charge** et **Approximatif** ci-dessous sont converties ; tout
le reste est omis.

| Fonctionnalité DaVinci Resolve | État | Résultat |
| --- | --- | --- |
| Sélection de la timeline | Approximatif | Utilise la timeline active lorsqu’elle est identifiée, ou la première timeline sinon. Exportez des fichiers `.drt` individuels pour importer d’autres timelines. |
| Nom du projet, fréquence d’images et taille du canevas | Pris en charge | Repris depuis la timeline (le nom du projet se rabat sur le nom du projet Resolve). |
| Pistes vidéo et audio | Pris en charge | Importées dans l’ordre. |
| Indicateurs de piste (visibilité, muet, verrouillage, routage) | Non importé | Omis. |
| Clips, points de coupe, espaces, rognages source et activation des clips | Pris en charge | Les positions relatives au début de la timeline, les rognages source, l’index de flux, la fréquence d’images du média et l’état activé du clip sont conservés. |
| Clips superposés | Approximatif | Déplacés sur des pistes adjacentes. |
| Références média basées sur des fichiers | Pris en charge | Les chemins locaux sont résolus et les fichiers hors ligne conservent leur chemin pour la reconnexion. Les clips sans source fichier sont ignorés. |
| Clips composés et timelines imbriquées | Approximatif | Deviennent des séquences repliées. Les timelines imbriquées ayant une fréquence d’images ou une taille de canevas différente sont conformées au projet englobant ; les clips plus courts qu’une image de sortie après conformation sont ignorés. |
| Transitions (`Sm2TiTransition`) | Approximatif | Les transitions vidéo et audio entre clips contigus deviennent les transitions de coupe Shrimply correspondantes ; les transitions aux extrémités deviennent des fondus d’entrée ou de sortie. |
| Sous-titres (`SubtitleTrackVec`) | Approximatif | Les éléments de sous-titres en texte brut sont importés comme sous-titres Shrimply avec le style par défaut ; les éléments de sous-titres illisibles sont ignorés. |
| Changements de vitesse et recalage temporel | Non importé | Omis ; les clips sont lus à vitesse normale. Exportez `.otio` ou `.fcpxml` depuis Resolve pour transférer les changements de vitesse. |
| Effets, titres et compositions Fusion, et étalonnages | Non importé | Omis. |
| Marqueurs de clip | Non importé | Omis. Exportez `.otio`, `.fcpxml` ou `.xml` depuis Resolve pour transférer les marqueurs. |
| Effets audio et routage Fairlight | Non importé | Omis. |

## Exportation vers DaVinci Resolve

Shrimply n’écrit pas de bases de données `.drp` ou `.drt` natives. Pour
envoyer une timeline Shrimply vers DaVinci Resolve, exportez l’un des formats
d’échange pris en charge par Resolve sous **Exporter → Type de fichier** :

- **[Final Cut Pro XML](final-cut-pro.md)** (`.fcpxml`) — Meilleure fidélité
  globale pour les images clés, transformations, recadrages, modes de fusion,
  recalage temporel, titres, sous-titres et effets courants.
- **[Final Cut Pro 7 XML](premiere.md)** (`.xml`) — Bonne alternative pour les
  timelines à fréquence entière ou NTSC avec groupes A/V liés et images clés.
- **[OpenTimelineIO](otio.md)** (`.otio`) — Structure de montage épurée,
  séquences repliées, vitesse constante et marqueurs.
- **[CMX 3600 EDL](edl.md)** (`.edl`) — Coupes sur une seule piste, fondus
  enchaînés et marqueurs pour les flux de conformation traditionnels.
