# OpenTimelineIO

Ouvrez une timeline `.otio` simple (`Timeline.1` / `Stack.1`) et choisissez la
taille du canevas et la fréquence d’images dans la boîte de dialogue
d’importation. Faites correspondre les paramètres de la séquence d’origine pour
obtenir la synchronisation la plus fidèle. Consultez
[Importer](../import.md#media-handling-on-import) pour la prise en charge des
fichiers MKV et WebM.

Seules les lignes **Pris en charge** et **Approximatif** ci-dessous sont
converties ; tout le reste est omis.

| Fonctionnalité OTIO | Statut | Résultat |
| --- | --- | --- |
| Nom du projet | Pris en charge | Repris du nom de la timeline, ou à défaut du nom du fichier `.otio`. |
| Taille du canevas et fréquence d’images | Non importé | Choisies dans la boîte de dialogue d’importation (le schéma OTIO de base ne les enregistre pas). |
| Pistes vidéo et audio | Pris en charge | L’ordre des pistes et leur état d’activation sont conservés. Les types de pistes non pris en charge sont ignorés. |
| Clips et espaces (`Clip.1`, `Clip.2`, `Gap.1`, `Filler.1`) | Pris en charge | Les positions de coupe cumulent les temps sources et s’arrondissent à la grille d’images de sortie. Les clips plus courts qu’une image sont ignorés ; un espace en fin de piste peut ne pas prolonger la timeline. |
| Coupes sources et timecode média | Pris en charge | Utilise `source_range`, ou `available_range` s’il est omis, en soustrayant le timecode de début de `available_range`. |
| Médias locaux (`ExternalReference.1`) | Pris en charge | Prend en charge les chemins absolus, les chemins relatifs au fichier `.otio` et les URL `file:`. Utilise la référence média active lorsqu’il en existe plusieurs. Les fichiers locaux hors ligne conservent leurs chemins pour pouvoir être reliés ultérieurement. |
| Piles et pistes imbriquées | Approximatif | Deviennent des séquences repliées modifiables avec les coupes appliquées. Ne lit que le type de média correspondant à la piste parente. |
| Fondus SMPTE (`Transition.1`) | Approximatif | Deviennent des fondus enchaînés centrés entre des clips adjacents, ou des fondus d’entrée/sortie aux extrémités des clips. Les décalages asymétriques sont approximés et les durées peuvent être limitées aux clips adjacents. |
| Lecture à vitesse constante (`LinearTimeWarp.1`) | Approximatif | Les déformations temporelles linéaires non nulles et activées sur des clips basés sur des fichiers modifient la vitesse de lecture tout en conservant la durée du montage. S’il en existe plusieurs sur un même clip, seule la dernière s’applique. |
| Couleur unie Kdenlive (`GeneratorReference.1`) | Pris en charge | `kdenlive:SolidColor` sur une piste vidéo devient un arrière-plan uni Shrimply. |
| Clips désactivés | Non importé | Conservés comme des espaces. |
| Médias manquants, URL distantes, séquences d’images et autres générateurs | Non importé | Conservés comme des espaces. |
| Arrêts sur image (vitesse nulle), rampes de vitesse et autres effets | Non importé | Omis. |
| Transitions autres que les fondus | Non importé | Deviennent des coupes franches. |
| Marqueurs et timecode de début de timeline | Non importé | Omis. |
| Paquets OTIO (`.otioz`, `.otiod`) | Non importé | Non acceptés ; exportez une timeline `.otio` simple avec des fichiers médias distincts. |
