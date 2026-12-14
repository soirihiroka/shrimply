# Montage

Créez un projet, définissez la taille du canevas et sa fréquence d’images, puis ajoutez des médias sur la
timeline.

## Espace de travail

L’**aperçu** affiche le montage. La **timeline** organise les plans. Sélectionnez un plan
pour modifier ses paramètres dans l’**inspecteur**.

## Pistes

| Piste | Contenu |
| --- | --- |
| Vidéo | Séquences vidéo, images, texte et visuels générés. Les pistes supérieures s’affichent par-dessus les pistes inférieures. |
| Audio | Son, enregistrements et voix générées. |
| Sous-titres | Sous-titres synchronisés que vous pouvez incruster au rendu ou [exporter séparément](#captions-and-plain-text). |
| Commentaires | Notes sur la timeline exclues de l’aperçu et de l’exportation. |

## Montage sur la timeline

- Faites glisser un plan pour le déplacer. Faites glisser un bord pour le rogner.
- Appuyez sur <kbd>S</kbd> pour couper au niveau de la tête de lecture ou sur <kbd>Q</kbd> pour effectuer un rognage propagé.
- Utilisez **Grouper** pour déplacer ensemble des plans liés ou **Replier la séquence** pour les
  imbriquer sur la timeline.

## Médias et formats pris en charge

Placez la tête de lecture à l’instant de départ souhaité, sélectionnez la piste de destination et
cliquez sur <img class="action-icon" src="../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/value-increase-symbolic.svg" alt="Ajouter"> **Ajouter**
dans les commandes de cette piste pour choisir
<img class="action-icon" src="../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/document-open-symbolic.svg" alt="Importer"> **Importer un média…**
ou **Importer des sous-titres…**, ou faites glisser des fichiers directement sur la timeline. Si plusieurs
pistes de ce type sont sélectionnées, le fichier est placé sur chacune d’elles.

Les fichiers vidéo et audio ne peuvent être importés que sur des pistes vidéo ou audio. Les fichiers WebVTT
ne peuvent être importés que sur des pistes de sous-titres. L’importation de fichiers MKV et WebM demande
confirmation avant d’effectuer un remuxage sans perte vers MP4 dans le répertoire du fichier source.
Un fichier MP4 existant n’est jamais écrasé. La timeline utilise le nouveau fichier MP4 et, après
une importation réussie, une boîte de dialogue propose de conserver ou de supprimer le fichier d’origine (la conservation est
le choix par défaut ; annuler ou échouer ne le supprime jamais).

### Formats pris en charge

| Type | Formats |
| --- | --- |
| Conteneurs vidéo pour la timeline | MP4 et MOV |
| Entrées vidéo nécessitant un remuxage | MKV et WebM. Shrimply copie les flux compressés dans un fichier MP4 et insère ce fichier. L’importation échoue en cas de codecs incompatibles, de pièces jointes ou de données de paquets supplémentaires telles que la transparence VP9 dans WebM. |
| Codecs vidéo | H.264/AVC, H.265/HEVC, AV1, VP8, VP9 et autres codecs pris en charge par le décodeur matériel FFmpeg du backend GPU actif |
| Camera RAW (module complémentaire optionnel) | Blackmagic RAW (`.braw`) et RED (`.r3d`) via [Codecs non libres](integrations/nonfree-codecs.md) |
| Images et documents | JPEG, JPEG XL, PNG, WebP, HEIC/HEIF, AVIF, TIFF, BMP, GIF, SVG et PDF |
| Audio | AAC, AIFF, ALAC, FLAC, M4A, MP3, Ogg, Opus et WAV |
| Sous-titres | WebVTT |
| Images multicouches | PSD et Krita |
| Contenu 3D | OBJ, GLB et PLY |
| Scènes externes et procédurales | [Blender](integrations/blender.md), [Manim](integrations/manim.md) et [Ebi](#ebi-clips) |

La lecture et le décodage vidéo nécessitent un GPU pris en charge. Consultez les
[configurations requises](install.md). Pour convertir des timelines existantes provenant d’autres
logiciels de montage, consultez [Importation](import.md).

### Plans Ebi

Faites glisser un fichier `.ebi` sur une piste vidéo (l’ancienne extension `.sanim` est également
acceptée). L’enregistrement du script, d’un module importé ou d’un fichier de données actualise le
plan. Allongez le plan si l’animation devient plus longue. Les valeurs exposées avec
[`reflect(...)`](../ebi/variables.md#reflected-inputs) apparaissent dans l’inspecteur.

En ligne de commande, utilisez `shrimply ebi get --help` et
`shrimply ebi set --help` pour inspecter ou modifier les paramètres réfléchis.

### Créer et enregistrer des médias

- **Créer un média :** Utilisez **Ajouter** à un emplacement vide d’une piste. Les nouveaux éléments s’arrêtent
  avant le plan suivant. La synthèse vocale et la génération vidéo nécessitent un
  [serveur de calcul](../compute-server/install.md).
- **Enregistrement d’écran :** Sur une piste vidéo, ouvre le sélecteur de capture du système et
  s’arrête avant le plan suivant sur cette piste.
- **Microphone :** Sur une piste audio, enregistre depuis l’entrée par défaut.

La lecture avance pendant l’enregistrement, et le plan enregistré commence à la position initiale
de la tête de lecture.

## Modificateurs, images clés et transitions

Les modificateurs s’exécutent de haut en bas. Sélectionnez un plan pour voir ses modificateurs disponibles
dans l’inspecteur. Utilisez **Coller les modificateurs** pour réutiliser une pile copiée sur un autre
plan.

- **Images clés et animation :** Ajoutez une image clé au niveau de la tête de lecture, puis utilisez le
  graphique d’images clés pour ajuster le minutage et les courbes d’interpolation. Utilisez les
  [expressions de propriété](../ebi/expressions.md) pour les animations procédurales.
- **Lecture :** Utilisez **Options → Lecture → Fréquence d’images** pour limiter la fréquence de mise à jour d’un
  plan visuel et de ses propriétés animées par images clés. Choisissez **Native** pour la cadence
  habituelle de la source. Cette limite s’applique à l’aperçu et à l’exportation, et le
  graphique d’images clés conserve son minutage sur la timeline. Le panneau Lecture propose également
  la vitesse et la répétition lorsque cela est pris en charge.
- **Modificateurs vidéo :** Les modificateurs vectoriels agissent sur les tracés et les modificateurs matriciels agissent
  sur les pixels. Un modificateur qui convertit l’un vers l’autre modifie la liste des modificateurs
  pouvant le suivre.
- **Transitions :** Faites glisser vers l’intérieur depuis le coin **supérieur gauche** ou **supérieur droit** d’un
  plan vidéo ou audio pour ajouter un fondu d’entrée ou de sortie, et faites glisser la poignée
  intérieure pour en modifier la durée. Pour ajouter une transition entre des plans, cliquez sur le **haut de
  la coupe** là où deux plans se touchent sur la même piste (supprimez d’abord les fondus de bord séparés),
  faites glisser l’une des poignées extérieures pour la redimensionner, ou cliquez dessus pour modifier ses paramètres dans
  l’inspecteur.

## Exportation

<span id="export-types"></span>

### Vidéo et animation

| Codec vidéo | Types de fichiers | Encodeurs matériels | Transparence |
| --- | --- | --- | --- |
| H.264, H.265 | MP4, MOV, MKV, AVI | NVIDIA NVENC (Linux et Windows), VA-API (AMD et Intel sous Linux), VideoToolbox (macOS), MediaCodec (Android) | Non |
| AV1 | MP4, MKV, WebM, AVI | NVIDIA NVENC (Linux et Windows) | Non |
| VP8 | MKV, WebM, AVI | CPU uniquement | MKV et WebM |
| VP9 | MP4, MKV, WebM, AVI | CPU uniquement | MKV et WebM |
| ProRes | MOV, MKV, AVI | CPU uniquement | Profils 4444 et 4444 XQ |
| PNG | MOV, MKV, AVI | CPU uniquement | Oui |
| QuickTime Animation | MOV | CPU uniquement | Oui |
| FFV1 | MP4, MOV, MKV, AVI | CPU uniquement | Oui |
| PNG animé | APNG | CPU uniquement | Oui |
| GIF | GIF | CPU uniquement | Alpha de l’arrière-plan inférieur à 128 |

La disponibilité des encodeurs dépend de votre version et de votre appareil. H.264, H.265 et AV1
disposent également d’encodeurs logiciels. Android peut utiliser des encodeurs logiciels MediaCodec pour
H.264 et H.265 lorsque l’appareil les fournit.

### Audio

| Codec audio | Fichiers audio autonomes | Conteneurs vidéo |
| --- | --- | --- |
| Shrimply AAC, AAC (FFmpeg) | Aucun | MP4, MOV, MKV, AVI |
| AudioToolbox AAC (macOS) | Aucun | MP4, MOV, MKV |
| Opus | Opus, Ogg | MP4, MKV, WebM |
| PCM (16 bits) | WAV | MP4, MOV, MKV, AVI |
| FLAC | FLAC, Ogg | MKV, AVI |
| MP3 | MP3 | MKV, AVI |
| Vorbis | Ogg | MKV, WebM |

### Sous-titres et texte brut

| Format ou option | Sortie |
| --- | --- |
| **YTT** | Style YouTube, placement, annotations ruby et segments minutés. |
| **ASS** | Style, placement, rotation et apparitions minutées. Le texte vertical devient horizontal. |
| **WebVTT** | Emphase, annotations ruby, minutage intra-bloc, CSS pris en charge et placement. Le texte pivoté devient horizontal. |
| **SRT** | Texte et emphase. Les annotations ruby deviennent `base (annotation)`. |
| **TXT** | Texte des sous-titres avec sauts de ligne et lignes vides entre les sous-titres. |
| **Pistes** | Fusionne les pistes activées ou exporte un fichier par piste sous le nom `name-track-N.extension`. Les sous-titres vides sont ignorés. |

<span id="command-line-rendering"></span>
Pour le rendu sans interface graphique en ligne de commande, consultez [CLI](cli.md#render-a-project).
