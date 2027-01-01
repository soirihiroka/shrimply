# CMX 3600 EDL

Shrimply exporte des listes de décisions de montage CMX 3600 (`.edl`) pour les
flux traditionnels de conformation et d’étalonnage. Shrimply n’importe pas les
fichiers `.edl`. Consultez
[Échange de timelines](../interchange.md#media-handling) pour les exigences
relatives aux chemins des médias locaux.

## Exportation

Choisissez **CMX 3600 EDL (`.edl`)** sous **Exporter → Type de fichier**.
Nécessite une seule piste vidéo activée avec des médias locaux, jusqu’à 999
événements et une fréquence d’images de 23,976, 24, 25, 29,97 ou 30 ips
(timecode sans saut d’images sous 24 heures).

| Fonctionnalité Shrimply | Statut | Contenu de l’EDL |
| --- | --- | --- |
| Piste vidéo unique activée | Pris en charge | Une piste vidéo (`V`) avec numéros d’événement séquentiels (`001`–`999`). Plusieurs pistes ou des pistes audio sont rejetées — utilisez plutôt `.xml`, `.fcpxml`, `.kdenlive` ou `.otio`. |
| Coupes, espaces et rognages source | Pris en charge | Timecodes d’entrée/sortie source et d’enregistrement, plus les commentaires `* FROM CLIP NAME:` et l’URL de fichier `* FROM CLIP:`. |
| Fondus enchaînés de coupe | Approximatif | Les transitions entre clips contigus sont exportées comme codes de montage de fondu enchaîné (`D`) avec durée en images. |
| Vitesse avant constante | Approximatif | Les vitesses avant constantes différentes de 1× sont exportées comme entrées de mémoire de mouvement `M2`. La lecture inversée, les arrêts sur image et les rampes de vitesse variables sont rejetés. |
| Commentaires de timeline et marqueurs de clip | Approximatif | Exportés comme commentaires `* LOC:` avec timecode, nom de couleur et texte. |
| Pistes ou clips désactivés | Non exporté | Ignorés. |
| Pistes audio, flux alternatifs, transformations, opacité, effets, générateurs, titres, sous-titres et séquences repliées | Non exporté | Omis (ou rejetés pour les flux alternatifs) ; utilisez `.fcpxml`, `.xml`, `.kdenlive` ou `.otio` pour des timelines plus riches. |
