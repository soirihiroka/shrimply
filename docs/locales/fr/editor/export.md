# Exportation

Cliquez sur **Exporter** (<kbd>Ctrl+E</kbd> / <kbd>⌘E</kbd>) dans la barre
d’en-tête pour effectuer le rendu de la timeline en fichiers vidéo, animation,
audio ou sous-titres.

## Timelines modifiables

Sur ordinateur, choisissez un format de timeline dans **Exporter → Type de fichier**. Conservez les fichiers sources avec la timeline et rétablissez les liens si vous les déplacez.

Exporte les coupes et les liens vers les médias locaux. Les effets, titres, sous-titres et séquences imbriquées sont omis.

- **Final Cut Pro 7 XML** (`.xml`) — Adobe Premiere Pro, DaVinci Resolve
- **Final Cut Pro XML** (`.fcpxml`) — Final Cut Pro
- **OpenTimelineIO** (`.otio`) — DaVinci Resolve, Kdenlive
- **CMX 3600 EDL** (`.edl`) — Coupes vidéo uniquement. Activez une seule piste vidéo. Le son et les effets sont omis.

<span id="export-types"></span>

## Vidéo et animation

Tous les codecs vidéo, sauf GIF, PNG animé, PNG, QuickTime Animation et FFV1,
exigent une largeur et une hauteur de canevas paires (divisibles par 2).

| Codec vidéo | Conteneurs | Encodeurs matériels | Transparence |
| --- | --- | --- | --- |
| H.264, H.265 | MP4, MOV, MKV, AVI | NVIDIA NVENC (Linux et Windows), VA-API (AMD et Intel sur Linux), VideoToolbox (macOS), MediaCodec (Android), WebCodecs (Web) | Non |
| AV1 | MP4, MKV, WebM, AVI | NVIDIA NVENC (Linux et Windows), WebCodecs (Web) | Non |
| VP8 | MKV, WebM, AVI | CPU (plus WebCodecs si pris en charge) | MKV et WebM (bureau) |
| VP9 | MP4, MKV, WebM, AVI | CPU (plus WebCodecs si pris en charge) | MKV et WebM (bureau) |
| ProRes | MOV, MKV, AVI | CPU uniquement | Profils 4444 et 4444 XQ |
| PNG | MOV, MKV, AVI | CPU uniquement | Oui |
| QuickTime Animation | MOV | CPU uniquement | Oui |
| FFV1 | MP4, MOV, MKV, AVI | CPU uniquement | Oui |
| PNG animé | APNG | CPU uniquement | Oui |
| GIF | GIF | CPU uniquement | Alpha d’arrière-plan inférieur à `128` |

H.264, H.265 et AV1 incluent également des encodeurs CPU de secours sur
ordinateur, et Android peut basculer vers des encodeurs logiciels MediaCodec
lorsque l’appareil en fournit. Dans l’[éditeur Web](web.md), la boîte de
dialogue d’exportation vérifie la résolution et la fréquence d’images par
rapport aux capacités WebCodecs du navigateur avant l’encodage.

### Exportation d’une image unique

Pour capturer une image fixe PNG à la tête de lecture actuelle sans ouvrir la
boîte de dialogue d’exportation, faites un clic droit sur un plan vidéo ou une
piste vidéo sur la timeline et choisissez **Copier l’image** ou **Enregistrer
l’image…**.

## Audio

Pour exporter directement des plans audio sélectionnés, faites un clic droit
dessus sur la timeline et choisissez **Exporter l’audio…**, ou choisissez un
format audio uniquement dans la boîte de dialogue principale **Exporter** :

| Codec audio | Fichiers audio autonomes | Conteneurs vidéo |
| --- | --- | --- |
| Shrimply AAC, AAC (FFmpeg) | Aucun | MP4, MOV, MKV, AVI |
| AudioToolbox AAC (macOS) | Aucun | MP4, MOV, MKV |
| Opus | Opus, Ogg | MP4, MKV, WebM |
| PCM (16 bits) | WAV | MP4, MOV, MKV, AVI |
| FLAC | FLAC, Ogg | MKV, AVI |
| MP3 | MP3 | MKV, AVI |
| Vorbis | Ogg | MKV, WebM |

## Sous-titres et texte brut

Les conteneurs vidéo peuvent intégrer directement des flux de sous-titres
(`MOV_TEXT` dans MP4/MOV, `WebVTT` dans WebM, `SubRip` dans MKV), ou vous pouvez
exporter des fichiers de sous-titres autonomes :

| Format ou option | Sortie |
| --- | --- |
| YTT | Style YouTube, placement, annotations ruby et segments minutés. |
| ASS | Style, placement, rotation et apparitions minutées (le texte vertical devient horizontal). |
| WebVTT | Emphase, annotations ruby, minutage intra-bloc, CSS pris en charge et placement (le texte pivoté devient horizontal). |
| SRT | Texte et emphase (les annotations ruby deviennent `base (annotation)`). |
| TXT | Texte brut avec sauts de ligne et lignes vides entre les blocs. |
| Pistes | Fusionne les pistes activées en un seul fichier ou exporte `name-track-N.ext` par piste (les blocs vides sont ignorés). |

<span id="command-line-rendering"></span>
Pour le rendu sans interface graphique dans le terminal, consultez [CLI](cli.md#render-a-project).
