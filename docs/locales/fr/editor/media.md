# Médias

## Ajouter des fichiers et formats pris en charge

Faites glisser des fichiers sur la [Timeline](timeline.md) ou dans le Chutier,
ou sélectionnez une piste et choisissez **Ajouter → Importer un média…** (ou
**Importer des sous-titres…** sur une piste de sous-titres). Les fichiers vidéo
et audio se placent sur des pistes vidéo ou audio ; les fichiers WebVTT se
placent sur des pistes de sous-titres.

### Coller des liens multimédias

Sur ordinateur, collez un lien dans la timeline et choisissez **Coller le texte** ou **Coller le média**. Le fichier importé conserve son URL source. YouTube et X utilisent la version locale de [yt-dlp](https://github.com/yt-dlp/yt-dlp#update). Mettez-la à jour avec votre gestionnaire de paquets. Pour une page Pixabay, choisissez le téléchargement dans le navigateur.

### Remultiplexage MKV et WebM

L’ouverture d’un fichier `.mkv` ou `.webm` demande confirmation avant de copier
sans perte ses flux dans un nouveau fichier `.mp4` dans le même dossier (les
fichiers `.mp4` existants ne sont jamais écrasés). Après l’insertion, une boîte
de dialogue propose de conserver ou de supprimer le fichier d’origine ; le
conserver est le choix par défaut, et une annulation ou un échec ne le supprime
jamais. Les fichiers contenant des codecs incompatibles, des pièces jointes ou
des paquets alpha VP9 ne peuvent pas être remultiplexés.

### Formats pris en charge

| Catégorie | Formats |
| --- | --- |
| Conteneurs vidéo de la timeline | MP4 et MOV |
| Entrées vidéo remultiplexées | MKV et WebM (copiés sans perte en MP4 à l’importation) |
| Codecs vidéo | H.264/AVC, H.265/HEVC, AV1, VP8, VP9 et codecs pris en charge par le décodeur matériel FFmpeg de votre backend GPU |
| RAW caméra (extension bureau) | RED R3D (`.r3d`) et Blackmagic RAW (`.braw`) via [Codecs non libres](integrations/nonfree-codecs.md) |
| Images et documents | JPEG, JPEG XL, PNG, WebP, HEIC/HEIF, AVIF, TIFF, BMP, GIF, SVG et PDF |
| Illustrations multicouches | Photoshop (`.psd`) et Krita (`.kra`, statique ou animé) |
| Audio | AAC, AIFF, ALAC, FLAC, M4A, MP3, Ogg, Opus et WAV |
| Sous-titres | WebVTT (`.vtt`) |
| Contenu 3D | OBJ, GLB, PLY et 3D Gaussian Splatting |
| Scènes procédurales et externes | [Ebi](#ebi-clips) (`.ebi` / `.sanim`), [Blender](integrations/blender.md) (`.blend`) et [Manim](integrations/manim.md) (`.py`) |

Pour convertir des projets provenant d’autres logiciels de montage vidéo,
consultez [Importer](import.md). Pour les plans générés de voix, vidéo et audio,
consultez [IA locale](integrations/local-ai.md) et [Google AI](integrations/google-ai.md).

## Krita et images multicouches

Les plans PSD et `.kra` exposent des boutons individuels de visibilité de calque
dans l’Inspecteur. Les fichiers `.kra` animés utilisent la fréquence d’images et
la plage de lecture enregistrées dans Krita, y compris la dernière image :

- Ouvrez **Krita → Mode** dans l’Inspecteur pour basculer entre **Vidéo** (lit
  les dessins image par image, les images clés d’opacité et les masques de
  Transformation libre animés) et **Image unique** (fige l’image et le masque de
  transformation actifs lors de l’enregistrement du fichier, tout en conservant
  la durée du plan et les bascules de calques).
- Les liens audio Krita sont ignorés (importez les fichiers de bande-son
  séparément sur une piste audio). Les masques de déformation (warp), cage,
  fluidité (liquify) et maillage (mesh) ne sont pas pris en charge.

## Plans Ebi

Faites glisser un fichier `.ebi` sur une piste vidéo, ou créez un script intégré
via **Chutier → + → Nouveau fichier Ebi** (les anciens fichiers `.sanim`
fonctionnent également). L’enregistrement du script, d’un module importé ou d’un
fichier de données recharge automatiquement le plan :

- Les valeurs déclarées avec [`reflect(...)`](../ebi/variables.md#reflected-inputs)
  apparaissent comme contrôles dans l’onglet Effet de l’Inspecteur, et les
  valeurs `export` / `sig` se connectent entre plans sous Signaux (ou via
  `shrimply ebi get` et `shrimply ebi set`).
- Passez à **Source** dans l’Inspecteur pour éditer le script (et activez
  **Aperçu** pour lire la scène isolée), ou ouvrez
  [Oscilloscopes](index.md#scopes-and-audio-monitor) pour inspecter l’Arbre
  d’éléments Ebi en direct et sélectionner des éléments sur le canevas.
- Les repères nommés [`wait_until("cue", at=...)`](../ebi/animation.md#sync-with-narration)
  apparaissent le long du bord inférieur du plan. Faites glisser un marqueur de
  repère horizontalement sur la timeline (ou modifiez son horodatage dans
  l’Inspecteur) pour recaler les pauses sur la narration sans décaler les
  repères suivants.

## Contenu 3D

Importez des fichiers `.obj`, `.glb`, `.ply` ou 3D Gaussian Splatting sur une
piste vidéo, ou créez une scène vide avec **Ajouter → Ajouter un plan… → Scène
3D**. Sur les scènes `.obj`, ajoutez des lumières, des plans de sol et des
primitives 3D via les [modificateurs de Scène 3D](effects.md#modifier-catalog).
Pour faire correspondre la caméra 3D à des images réelles sur une autre piste,
consultez le [suivi de caméra 3D](integrations/local-ai.md#segmentation-tracking-and-ocr).

## Sous-titres

Ajoutez une piste de sous-titres et glissez-y un fichier `.vtt` (**Ajouter →
Importer des sous-titres…**), créez des blocs manuellement ou transcrivez une
piste audio avec la [reconnaissance vocale de l’IA locale](integrations/local-ai.md#speech-and-voice) :

- Sélectionnez un plan de sous-titres pour modifier son texte et son sens
  d’écriture (Horizontal, Vertical RTL, Vertical LTR, Pivoté LTR, Pivoté RTL)
  dans **Texte**.
- Activez les surcharges de Mise en page et d’Apparence par plan (police,
  échelle, couleurs de texte/d’arrière-plan et style de bordure) dans **Effet**.
- Définissez la taille de police et l’arrière-plan des sous-titres à l’échelle du
  projet dans **Paramètres → Apparence**, les balises de langue de piste dans
  **Piste** et les options de sortie des sous-titres dans
  [Exportation](export.md#captions-and-plain-text).
