# Kdenlive

L’ouverture d’un fichier `.kdenlive` convertit la timeline active en un nouveau
projet Shrimply. Cette conversion est unidirectionnelle. L’importation utilise
les chemins des médias d’origine et ignore les proxys. Consultez
[Importer](../import.md#media-handling-on-import) pour la prise en charge des
fichiers MKV et WebM.

Seules les lignes **Pris en charge** et **Approximatif** ci-dessous sont
converties ; tout le reste est omis.

## Projet et timeline

| Fonctionnalité Kdenlive | Statut | Résultat |
| --- | --- | --- |
| Fréquence d’images et taille du canevas | Pris en charge | Reprises depuis le profil du projet. |
| Rapport de pixels, mode de balayage, métadonnées de couleur, nom du profil et paramètres audio | Non importé | Shrimply conserve ses propres valeurs par défaut. |
| Nom du projet | Approximatif | Nom du fichier `.kdenlive`. Le titre du projet Kdenlive est ignoré. |
| Ordre des pistes vidéo et audio | Pris en charge | Les pistes noires et les pistes d’aperçu de timeline sont ignorées. |
| État d’activation des pistes | Pris en charge | Le réglage de masquage de Kdenlive (audio, vidéo ou les deux) devient l’état activé/désactivé de la piste. |
| Noms, verrouillages, hauteur, réduction, ciblage et effets de piste | Non importé | Ignorés. |
| Espaces, positions des clips, points d’entrée/sortie et durées sources | Pris en charge | Les positions, espaces et points de coupe suivent la fréquence d’images du projet. |
| Les deux couloirs d’une même piste Kdenlive | Approximatif | Chaque couloir non vide devient une piste distincte. Les mixages entre couloirs sont ignorés. |
| Séquences imbriquées | Approximatif | Les séquences utilisées sur la timeline deviennent des séquences repliées. Les séquences inutilisées du chutier ainsi que les sous-titres à l’intérieur des séquences imbriquées sont exclus. |
| Mixages, fondus enchaînés, volets et compositions | Non importé | Ignorés. |
| Marqueurs de timeline et marqueurs de clip | Approximatif | Deviennent des commentaires avec leur texte. La longueur des plages est conservée. Les marqueurs ponctuels deviennent des commentaires d’une image. Les marqueurs de clip suivent les points de coupe et la vitesse de cette instance, y compris la lecture inversée. Les marqueurs d’une séquence imbriquée s’affichent sur la timeline active. Les commentaires qui se chevauchent sont placés sur des pistes séparées. Un clip à la fois audio et vidéo produit un seul commentaire. Les couleurs de catégorie utilisent la palette de Shrimply. Les commentaires ne se déplacent pas si vous modifiez ultérieurement le clip source. |
| Groupes de clips, zones, notes, dossiers du chutier, vignettes et clips inutilisés du chutier | Non importé | Ignorés. |
| Repères d’aperçu et état de l’interface de l’éditeur | Non importé | Ignorés. |

## Médias et générateurs

| Source Kdenlive | Statut | Résultat |
| --- | --- | --- |
| Fichiers vidéo et audio | Pris en charge | Importés avec le flux vidéo ou audio sélectionné. La lecture reste soumise à la prise en charge des médias par Shrimply. |
| JPEG, PNG, WebP, BMP, TIFF, GIF, SVG et PDF | Pris en charge | Importés en tant qu’images. Un PDF utilise sa première page. |
| Images multicouches Krita et PSD | Pris en charge | Les calques sont importés. La mise à l’échelle utilise le plus proche voisin. |
| Vitesse constante, lecture inversée et conservation de la hauteur | Pris en charge | La vitesse, l’inversion et le verrouillage de la hauteur sont conservés, y compris pour les coupes inversées. |
| Vitesse variable (remappage temporel) | Non importé | Les rampes de vitesse sont exclues. |
| Dimensions source, sélection de flux et rotation du média | Pris en charge | Importées lorsque le fichier les enregistre. |
| Proxys | Approximatif | Le fichier d’origine est utilisé. Le proxy est ignoré. |
| Couleur unie | Pris en charge | Importée comme arrière-plan uni, transparence comprise. |
| Barres de couleur | Approximatif | Importées sous forme de mire de test statique de Shrimply. Les styles de barres de Kdenlive ne correspondant pas, le style choisi est ignoré. |
| Bruit blanc | Approximatif | Importé en tant que vidéo et audio de bruit blanc Shrimply. Le motif du bruit et l’image stéréo ne sont pas reproduits, et un début rogné peut présenter un décalage. |
| Compteur, y compris son bip | Approximatif | La direction, le style de texte, le comptage drop-frame, les coupes et l’arrière-plan gris deviennent du texte animé. Les bips deviennent des clips sinusoïdaux séparés d’une image à 1 kHz. La police peut différer. Les anneaux, le réticule et le balayage de l’arrière-plan d’horloge sont exclus. |
| Autres générateurs et listes de lecture | Non importé | Conservés comme chemins de média que Shrimply pourrait ne pas lire. |
| Clips de titre et modèles de titre | Non importé | Exclus. |
| Séquences d’images et diaporamas | Non importé | Le minutage des diaporamas est exclu. |
| Espaces réservés de médias manquants | Non importé | Restent manquants. Shrimply conserve le chemin enregistré. |

Les barres de couleur, le bruit blanc et les clips de compteur sont généralement
stockés dans des fichiers `.mlt` distincts à côté du projet. Ces fichiers
doivent être lisibles lors de l’importation. Après la conversion, l’élément
Shrimply n’a plus besoin du fichier générateur.

## Effets vidéo

Seuls les effets activés sur un clip de la timeline sont importés. Les effets
appliqués au clip du chutier, à la piste ou à la séquence sont ignorés.

| Effet Kdenlive | Statut | Résultat |
| --- | --- | --- |
| Transformation | Approximatif | La position, l’échelle, la rotation, le point d’ancrage, l’opacité et leurs images clés sont importés, y compris l’échelle non uniforme. Les transformations empilées sont combinées. Le cisaillement et le découpage au milieu d’une pile peuvent présenter des écarts. |
| Modes de fusion Normal et Écran | Pris en charge | Les autres modes de fusion deviennent Normal. |
| Rognage | Approximatif | Un rognage rectangulaire animé est importé. Les bords arrondis, circulaires ou les remplissages colorés deviennent un simple rectangle. Un rognage après rotation peut suivre la source non pivotée. |
| Flou gaussien | Approximatif | Le floutage de la couleur seule, ou de l’alpha seul, est conservé. Tout autre choix de canal floute l’image entière. |
| Incrustation par chrominance | Approximatif | La couleur clé et la variance (mappée sur la similarité de Shrimply, animation comprise) sont importées. Une couleur clé animée devient une couleur unique. Les autres réglages d’incrustation utilisent les valeurs par défaut de Shrimply. |
| Saturation | Pris en charge | Importée comme correction colorimétrique, animation comprise. |
| Décalage de teinte | Pris en charge | Importé comme correction colorimétrique, animation comprise. |
| Lift / gamma / gain | Approximatif | Le canal rouge devient luminosité, gamma et valeur. Les différences entre canaux sont ignorées. |
| Fondu depuis ou vers le noir | Pris en charge | Importé comme fondu d’entrée ou fondu de sortie du clip. |
| Correction sélective des couleurs | Non importé | Ignorée. |
| Tout autre effet vidéo | Non importé | Ignoré. |

## Masques d’effet

| Masque Kdenlive | Statut | Résultat |
| --- | --- | --- |
| Formes alpha rectangle et ellipse | Approximatif | Couvre le rognage, le flou gaussien, l’incrustation par chrominance, la saturation, le décalage de teinte et Lift / Gamma / Gain. Le masque est appliqué à chaque modificateur du groupe. |
| Autres formes de masque, modes, groupes imbriqués ou groupes contenant d’autres effets | Non importé | Le masque et les effets groupés sont exclus. |

## Effets audio

| Fonctionnalité audio Kdenlive | Statut | Résultat |
| --- | --- | --- |
| Fondu d’entrée et de sortie du clip | Pris en charge | Importés comme fondus audio. |
| Gain constant | Pris en charge | Importé comme modificateur de gain en décibels. |
| Volume animé | Pris en charge | Les images clés de niveau deviennent un modificateur de gain. |
| Tout autre effet audio | Non importé | Ignoré. |
| Effets audio de piste et mixage | Non importé | Exclus. Seuls les effets sur le clip sont importés. |

## Sous-titres

| Fonctionnalité de sous-titres Kdenlive | Statut | Résultat |
| --- | --- | --- |
| Sous-titres sur la séquence active (ASS) | Approximatif | Le minutage, le texte, les sauts de ligne et les espaces insécables sont importés. |
| Sous-titres masqués | Pris en charge | Une piste de sous-titres masquée reste désactivée. |
| Polices, contours, position et autres styles | Approximatif | Remplacés par un sous-titre centré en bas de l’image. |
| Sous-titres dans les séquences imbriquées et autres formats de sous-titres | Non importé | Exclus. |

## Lorsque l’importation s’arrête

L’importation n’écrit rien si la structure du projet est invalide, ou si un
effet pris en charge ou un fichier associé dont il a besoin est mal formé. Cela
inclut un fichier de projet endommagé, une fréquence d’images ou une timeline
manquante, des valeurs incorrectes dans un effet pris en charge, ainsi qu’un
fichier PDF, une image multicouche, un fichier de sous-titres ou un fichier
générateur illisible.

Les sources MKV et WebM manquantes arrêtent l’importation. Les autres médias
manquants peuvent rester hors ligne pendant l’importation et apparaîtront comme
manquants lors de la lecture.
