# Kdenlive

Shrimply importe et exporte les fichiers de projet Kdenlive (`.kdenlive`, MLT
XML). L’importation utilise les chemins des médias d’origine et ignore les
proxys ; l’exportation écrit un projet `.kdenlive` autonome qui référence vos
fichiers médias locaux. Consultez
[Échange de timelines](../interchange.md#media-handling) pour la gestion des
chemins de médias et des fichiers MKV/WebM.

Seules les lignes **Pris en charge** et **Approximatif** sont transférées ;
tout le reste est omis.

## Projet et timeline

| Fonctionnalité Kdenlive | Importation | Exportation | Notes |
| --- | --- | --- | --- |
| Fréquence d’images et taille du canevas | Pris en charge | Pris en charge | Lues depuis et écrites dans le `<profile>` MLT. |
| Rapport de pixels, mode de balayage, métadonnées de couleur, nom du profil et paramètres audio | Non importé | Non exporté | Shrimply conserve ses valeurs par défaut à l’importation et écrit des métadonnées 709 progressives à pixels carrés à l’exportation. |
| Nom du projet | Approximatif | Pris en charge | L’importation utilise le nom du fichier `.kdenlive` ; l’exportation écrit le nom du projet Shrimply sur le tractor de la séquence principale. |
| Ordre des pistes vidéo et audio | Pris en charge | Pris en charge | Les pistes noires et d’aperçu de timeline sont ignorées à l’importation ; l’exportation crée un `black_track` standard ainsi que des tractors de pistes audio et vidéo. |
| État d’activation des pistes | Pris en charge | Pris en charge | Mappé vers et depuis l’attribut MLT `hide` (`audio`, `video` ou `both`). |
| Gain audio de la piste | Approximatif | Pris en charge | Les filtres constants `volume` / `gain` de piste sont mappés directement vers et depuis le gain de piste audio Shrimply. |
| Espaces, positions des clips, points d’entrée/sortie et durées sources | Pris en charge | Pris en charge | Les positions, les espaces `<blank>` et les points de coupe inclusifs MLT `in`/`out` suivent la fréquence d’images du projet. |
| Les deux couloirs d’une même piste Kdenlive | Approximatif | Non exporté | À l’importation, chaque couloir non vide devient sa propre piste et les mixages entre couloirs sont ignorés. |
| Séquences imbriquées | Approximatif | Approximatif | Les séquences imbriquées utilisées deviennent des séquences repliées à l’importation et des séquences `<tractor>` imbriquées dans `main_bin` à l’exportation. |
| Mixages, fondus enchaînés, volets et compositions | Non importé | Non exporté | Les mixages et compositions au niveau de la piste sont omis ; les fondus de bord de clip sont pris en charge (voir Effets vidéo/audio ci-dessous). |
| Repères de timeline et marqueurs de clip | Approximatif | Approximatif | Les repères de séquence et les couleurs de catégorie sont mappés vers et depuis les commentaires de timeline ; les marqueurs de clip s’attachent via `kdenlive:markers`. Les repères ponctuels durent une image à l’importation. |
| Groupes de clips, zones, notes, dossiers du chutier, vignettes et clips inutilisés du chutier | Non importé | Non exporté | Ignorés. |

## Médias et générateurs

| Source Kdenlive | Importation | Exportation | Notes |
| --- | --- | --- | --- |
| Fichiers vidéo et audio | Pris en charge | Pris en charge | Conserve le flux vidéo/audio sélectionné (`vstream`/`astream`) et l’état désactivé du clip. |
| JPEG, PNG, WebP, BMP, TIFF, GIF, SVG et PDF | Pris en charge | Pris en charge | Importés en tant qu’images (première page pour PDF) ; exportés comme producteurs `avformat` locaux. |
| Images multicouches Krita et PSD | Pris en charge | Pris en charge | Les calques sont importés avec une mise à l’échelle au plus proche voisin. |
| Vitesse constante, lecture inversée et conservation de la hauteur | Pris en charge | Pris en charge | Transféré via MLT `timewarp` (`warp_speed`, `warp_resource`, `warp_pitch`). Les arrêts sur image sont exportés avec le filtre MLT `freeze`. |
| Vitesse variable (remappage temporel) | Non importé | Non exporté | Les rampes de vitesse sont omises ; utilisez `.fcpxml` pour les rampes de vitesse. |
| Dimensions source, sélection de flux et rotation du média | Pris en charge | Pris en charge | La sélection de flux est transférée dans les deux sens ; la rotation EXIF/du conteneur est lue à l’importation. |
| Proxys | Approximatif | Non exporté | L’importation utilise toujours le chemin du fichier d’origine et ignore les proxys. |
| Couleur unie | Pris en charge | Pris en charge | Transférée via le producteur MLT `color`, canal alpha compris. |
| Barres de couleur | Approximatif | Approximatif | Mappé entre `frei0r.test_pat_B` et la Mire de test Shrimply. |
| Bruit blanc | Approximatif | Approximatif | Mappé entre MLT `noise` et le générateur Bruit blanc Shrimply. |
| Compteur, y compris son bip | Approximatif | Non exporté | Importé comme texte animé plus des clips sinusoïdaux d’une image à 1 kHz. |
| Clips de titre (`kdenlivetitle`) | Non importé | Approximatif | L’exportation écrit les clips texte Shrimply en XML `kdenlivetitle` (`QGraphicsTextItem`) avec police, taille, couleur, gras/italique et alignement. |
| Séquences d’images, diaporamas et espaces réservés de médias manquants | Non importé | Non exporté | Les chemins des médias manquants sont conservés pour la reconnexion à l’importation. |

Les barres de couleur, le bruit blanc et les clips de compteur dans les projets
Kdenlive sont généralement stockés dans des fichiers `.mlt` distincts à côté du
projet ; ces fichiers doivent être lisibles lors de l’importation.

## Effets vidéo

À l’importation, seuls les effets activés sur un clip de la timeline sont
importés (les effets sur le clip du chutier, la piste ou la séquence sont
ignorés).

| Effet Kdenlive | Importation | Exportation | Notes |
| --- | --- | --- | --- |
| Transformation (`qtblend`) | Approximatif | Approximatif | La position, l’échelle, la rotation, l’opacité et les images clés sont transférées dans les deux sens (échelle non uniforme comprise). Les transformations empilées sont combinées à l’importation. |
| Modes de fusion (`qtblend`) | Pris en charge | Pris en charge | Normal, Addition, Produit, Écran, Incrustation, Obscurcir, Éclaircir, Densité couleur -, Densité couleur +, Lumière dure, Lumière douce, Différence et Exclusion sont mappés nativement. Les modes non reconnus deviennent Normal. |
| Rognage (`qtcrop`) | Approximatif | Approximatif | Le recadrage rectangulaire animé est transféré dans les deux sens. Les bords arrondis, circulaires ou les remplissages colorés deviennent un simple rectangle à l’importation. |
| Flou gaussien, encadré et directionnel | Approximatif | Approximatif | `avfilter.gblur` conserve les plans RVB/Alpha/RVBA et les images clés ; `avfilter.dblur` conserve le rayon et l’angle ; le flou encadré est approximé par un flou gaussien à l’importation. |
| Incrustation couleur et luminance | Approximatif | Approximatif | `chroma` (couleur clé, similarité) et `frei0r.lumakey` (seuil, douceur, inversion) sont transférés avec images clés. |
| Lift / gamma / gain et balance des blancs | Pris en charge | Pris en charge | `lift_gamma_gain` RVB par canal et la température en kelvins de `frei0r.colgate` sont mappés vers et depuis l’Étalonnage Shrimply avec images clés. |
| Saturation, décalage de teinte, luminosité, contraste et `avfilter.eq` | Pris en charge | Pris en charge | Mappés vers et depuis Correction colorimétrique avec images clés (`avfilter.eq`, `frei0r.hueshift0r`, `brightness`). |
| LUT 3D (`avfilter.lut3d`) | Pris en charge | Pris en charge | Transfère directement le chemin du fichier LUT. |
| Inverser, miroir / retourner, pixelliser, vignettage, netteté, bichromie, postériser, seuil, lueur, relief, détection de contours, kaléidoscope, distorsion d’objectif, aberration chromatique, glitch, bruit / grain, tramage | Approximatif | Approximatif | Mappés vers et depuis les effets MLT/`frei0r`/`avfilter` correspondants avec paramètres animés lorsque pris en charge. |
| Fondu depuis ou vers le noir | Pris en charge | Pris en charge | Mappés vers et depuis les fondus d’entrée et de sortie du clip (`fade_from_black`, `fade_to_black`). |
| Correction sélective des couleurs, flou radial/zoom, ombre portée et autres effets vidéo | Non importé | Non exporté | Omis. |

## Masques d’effet

| Masque Kdenlive | Importation | Exportation | Notes |
| --- | --- | --- | --- |
| Formes alpha rectangle et ellipse (`mask_start-frei0r.alphaspot`) | Approximatif | Approximatif | Transfère position, taille, rotation, contour progressif, inversion et images clés pour tous les modificateurs vidéo pixellisés pris en charge listés ci-dessus. |
| Autres formes de masque, modes, groupes imbriqués ou groupes contenant d’autres effets non pris en charge | Non importé | Non exporté | Omis. |

## Effets audio

| Fonctionnalité audio Kdenlive | Importation | Exportation | Notes |
| --- | --- | --- | --- |
| Fondu d’entrée et de sortie du clip | Pris en charge | Pris en charge | Mappés vers et depuis les fondus audio du clip (`fadein`, `fadeout`). |
| Gain constant et volume animé | Pris en charge | Pris en charge | Mappés vers et depuis le modificateur Gain en décibels (`volume`) avec images clés. |
| Volume / gain de piste | Approximatif | Pris en charge | Le gain constant de piste est mappé vers et depuis `<filter mlt_service="volume">` de la piste. |
| Panoramique / balance, filtre passe-bas / passe-haut, changement de hauteur, EQ 3 bandes, compresseur, limiteur, noise gate, écho, chorus, trémolo, normalisation de sonie | Approximatif | Approximatif | Mappés vers et depuis `panner`, `avfilter.lowpass`, `avfilter.highpass`, `rbpitch`, `ladspa.1197`, `avfilter.acompressor`, `avfilter.alimiter`, `avfilter.agate`, `avfilter.aecho`, `avfilter.chorus`, `avfilter.tremolo` et `loudness` avec images clés. |
| Réverbération, distorsion et tout autre effet audio | Non importé | Non exporté | Omis. |

## Sous-titres

| Fonctionnalité de sous-titres Kdenlive | Importation | Exportation | Notes |
| --- | --- | --- | --- |
| Sous-titres sur la séquence active (ASS) | Approximatif | Non exporté | À l’importation, le minutage, le texte, les sauts de ligne et les espaces insécables sont importés avec le style centré en bas par défaut ; les pistes masquées restent désactivées. Pour exporter, enregistrez des sous-titres ASS autonomes via [Exportation](../export.md#captions-and-plain-text). |
| Sous-titres dans les séquences imbriquées et autres formats de sous-titres | Non importé | Non exporté | Omis. |

## Lorsque l’importation s’arrête

L’importation n’écrit rien si la structure du projet est invalide, ou si un
effet pris en charge ou un fichier associé dont il a besoin est mal formé. Cela
inclut un fichier de projet endommagé, une fréquence d’images ou une timeline
manquante, des valeurs incorrectes dans un effet pris en charge, ainsi qu’un
fichier PDF, une image multicouche, un fichier de sous-titres ou un fichier
générateur illisible.
