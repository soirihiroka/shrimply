# Adobe Premiere Pro

Shrimply importe les projets Premiere Pro natifs (`.prproj`) et les anciens
fichiers XML Final Cut Pro 7 (`.xml`, racine `xmeml`), et exporte au format
FCP7 XML (`.xml`) pour Premiere Pro. Dans Premiere Pro, choisissez **Fichier →
Exporter → Final Cut Pro XML** pour exporter une séquence (voir le
[guide d’exportation XML d’Adobe](https://helpx.adobe.com/premiere/desktop/render-and-export/export-files/export-a-project-as-a-final-cut-pro-xml-file.html)).
Les anciens fichiers `xmeml` provenant d’autres logiciels de montage, dont
DaVinci Resolve, suivent les mêmes règles. Consultez
[Échange de timelines](../interchange.md#media-handling) pour la gestion des
chemins de médias et des fichiers MKV/WebM.

## Importation

Seules les lignes **Pris en charge** et **Approximatif** ci-dessous sont
converties ; tout le reste est omis.

| Fonctionnalité Premiere Pro | Statut | Résultat |
| --- | --- | --- |
| Sélection de séquence | Approximatif | Seule la première séquence du fichier est importée. Exportez une séquence unique au format XML pour en choisir une autre. |
| Nom du projet, fréquence d’images et taille du canevas | Pris en charge | Récupérés depuis la séquence. Utilise la taille de canevas par défaut de Shrimply si les dimensions sont absentes. |
| Pistes vidéo et audio | Pris en charge | L’ordre des pistes et l’état activé/muet sont conservés. |
| Pistes stéréo éclatées (`.xml`) | Pris en charge | Les pistes de canaux stéréo appariées exportées par Premiere sont réassemblées en une seule piste. |
| Plans, coupes, espaces, rognages, index de flux et activation des plans | Pris en charge | Les plans vidéo, image et audio liés à un fichier conservent leur plage sur la timeline, leurs rognages source, leur durée, l’index de flux (`.xml`), les groupes A/V liés (`.xml`) et leur état activé/muet. |
| Plans qui se chevauchent | Approximatif | Déplacés sur des pistes adjacentes. |
| Chemins des médias locaux | Pris en charge | Résolus depuis le projet ou le fichier XML. Le format natif `.prproj` se rabat également sur les chemins relatifs enregistrés lorsque le projet et les médias sont déplacés ensemble. Les fichiers hors ligne conservent leurs chemins pour être reliés ultérieurement. |
| Vitesse constante, lecture inversée et arrêt sur image | Approximatif | La vitesse avant, la lecture inversée et les arrêts sur image sont importés tant depuis `.prproj` que `.xml` (`Time Remap`). Les rampes de vitesse variables sont omises. |
| Transitions | Approximatif | Les transitions de coupe (Fondu enchaîné, Fondu vers couleur, Volet, Iris, Volet horloge, Glissement, Poussée, Zoom, Rotation, Retournement, fondus enchaînés audio) et les fondus de bord sont approximés tant depuis `.prproj` que `.xml`. |
| Transformation, recadrage, opacité et modes de fusion (`.xml`) | Approximatif | Mouvement basique (position, échelle, rotation, ancrage), Recadrage, Opacité (images clés comprises) et modes de fusion `<compositeMode>` sont importés depuis `.xml`. Omis dans `.prproj`. |
| Niveaux audio, panoramique et filtres courants (`.xml`) | Approximatif | Niveaux audio, Panoramique audio (images clés comprises) et filtres vidéo/audio reconnus sont approximés depuis `.xml`. Omis dans `.prproj`. |
| Séquences imbriquées, caches couleur, barres et titres texte (`.xml`) | Approximatif | Les éléments `<sequence>` imbriqués deviennent des séquences repliées ; les générateurs Cache couleur, Barres et Texte deviennent des arrière-plans ou des plans texte modifiables dans `.xml`. Omis dans `.prproj`. |
| Marqueurs de séquence et de plan (`.xml`) | Approximatif | Les marqueurs de séquence deviennent des commentaires avec correspondance de couleur ; les marqueurs de plan sont attachés aux plans dans `.xml`. Omis dans `.prproj`. |
| Plans multicam, pistes de données, sous-titres et routage de mixage | Non importé | Omis. |

## Exportation

Choisissez **Final Cut Pro 7 XML (`.xml`)** sous **Exporter → Type de fichier**.
Nécessite une fréquence d’images entière ou NTSC.

| Fonctionnalité Shrimply | Statut | Ce que reçoit Premiere Pro |
| --- | --- | --- |
| Paramètres de séquence, pistes, coupes, rognages et index de flux | Pris en charge | Taille du canevas, fréquence, pistes vidéo/audio, activation des pistes et des plans, groupes A/V liés (`<link>`) et index de flux `<sourcetrack>`. |
| Vitesse constante, lecture inversée et arrêt sur image | Pris en charge | Exportés sous forme de `Time Remap` (pourcentage `speed` et drapeau `reverse`). Les rampes de vitesse variables sont omises. |
| Transitions de coupe et fondus de bord | Approximatif | Les transitions de coupe entre plans contigus et les fondus d’entrée/sortie des plans sont exportés comme éléments `<transitionitem>`. |
| Transformation, recadrage, opacité et modes de fusion | Approximatif | Mouvement basique (échelle, rotation, centre, point d’ancrage), Recadrage et Opacité sont exportés avec leurs images clés ; les modes de fusion sont exportés via `<compositeMode>`. |
| Modificateurs visuels et audio | Approximatif | Les modificateurs vidéo reconnus (flou, netteté, vignettage, inverser, lueur, incrustation couleur/luminance, correction colorimétrique/étalonnage, LUT, miroir, pixellisation, postérisation, seuil, relief, détection de contours, distorsion d’objectif, grain de film, ombre portée) et les modificateurs audio (filtre passe-bas/haut, hauteur, EQ, compresseur, limiteur, noise gate, écho, chorus, trémolo, réverbération, distorsion, sonie) sont exportés comme nœuds `<filter>` avec paramètres par images clés. |
| Gain et panoramique audio | Approximatif | Le gain combiné du plan et de la piste est exporté comme Niveaux audio (avec images clés) ; le panoramique est exporté comme Panoramique audio (avec images clés). |
| Générateurs et plans texte | Approximatif | Couleur unie, Mire de test, Bruit blanc et plans Texte sont exportés comme éléments `<generatoritem>`. |
| Séquences repliées | Approximatif | Exportées comme éléments `<sequence>` imbriqués dans `<clipitem>`. |
| Commentaires de timeline et marqueurs de plan | Approximatif | Exportés comme éléments `<marker>` de séquence et de plan avec correspondance de couleur. |
| Sous-titres et masques d’effet | Non exporté | Omis ; exportez les sous-titres séparément via [Exportation](../export.md#captions-and-plain-text). |
