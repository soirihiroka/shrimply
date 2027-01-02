# Modificateurs

Les modificateurs changent l’apparence ou le son d’un plan. Sélectionnez un plan et ouvrez **Effet**
dans l’inspecteur pour ajouter un modificateur et ajuster ses paramètres.

## Comment les modificateurs se combinent

Chaque modificateur agit sur le résultat de celui qui se trouve au-dessus. Pour créer un arrière-plan
pour un titre, utilisez **Correction des couleurs** afin de réhausser les tons chauds d’un coucher de soleil,
**Recadrage** pour cadrer le soleil et **Flou gaussien** pour adoucir les détails derrière
le texte.

![Le même coucher de soleil à chaque étape, du plan brut aux couleurs plus chaudes, puis un recadrage carré et un flou doux.](../img/editor-modifier-stages.svg)

Les modificateurs disponibles dépendent du clip et des effets déjà appliqués. **Vectoriser** transforme une image en tracés pour les effets vectoriels et les [transitions](transitions.md#visual-intros-and-outros). Vous pouvez ajouter **Flou gaussien**, **Inverser** et d'autres effets de pixels directement sur le texte et les formes. La source reste modifiable. Placez les effets de tracé tels que **Tracé tremblant** avant le premier effet de pixels. Déplacer **Transformation** avant ou après un flou détermine si vous mettez à l'échelle le dessin net ou le résultat flouté.

Utilisez **Pixelliser** lorsque vous souhaitez choisir la grille d'échantillonnage. Ce modificateur fonctionne aussi sur les images et la vidéo. Définissez les deux valeurs de **Taille** indépendamment. Par exemple, sur un canevas 1920 × 1080, une grille 320 × 270 avec un suréchantillonnage **Plus proche** donne à chaque échantillon un rectangle de 6 × 4. Utilisez **Pixelliser** pour contrôler directement la taille des blocs.

**Format des pixels** indique la largeur d'un échantillon divisée par sa hauteur à ce stade de la pile. Le modifier ajuste l'échelle horizontale de la prochaine **Transformation**, en ajoutant une Transformation centrée si nécessaire. La modification de cette échelle ou de la grille d'échantillonnage met à jour le rapport. Aucune valeur d'étirement distincte n'est enregistrée. Pour une transformation cisaillée, masquée ou pilotée par expression, modifiez directement la transformation.

Pour réutiliser un effet, choisissez **Copier** sur sa carte, puis **Coller les modificateurs** sur le clip cible. **Remplacer les propriétés** (<kbd>Ctrl+Shift+V</kbd> / <kbd>⌘⇧V</kbd>) remplace toutes les propriétés et tous les modificateurs du clip cible.

**Animer une marionnette Inochi2D à partir d'une vidéo**

1. Démarrez un serveur de calcul. La capture faciale utilise PyTorch sur le périphérique sélectionné et privilégie un GPU CUDA lorsqu'il est disponible. Pour un serveur de développement local, exécutez `make dev-compute-server`. La première configuration télécharge et vérifie les poids. L'image du serveur les inclut pour une utilisation hors ligne.
2. Dans l'éditeur de bureau, sélectionnez une vidéo et ajoutez **Inochi2D** comme premier modificateur activé. Choisissez **Serveur de capture** avant de sélectionner un modèle. La valeur par défaut s'exécute sur localhost. Un serveur distant reçoit des images JPEG redimensionnées de la vidéo, y compris l'arrière-plan. N'utilisez qu'un serveur de confiance.
3. Choisissez un fichier `.inp` ou `.inx` sous **Modèle**. La marionnette remplace l'image vidéo. Désactivez le modificateur pour revoir l'original.

Le visage le plus net de chaque image pilote les paramètres correspondants de la tête, des yeux, des sourcils et de la bouche. Les noms conventionnels tels que `Head:: Yaw-Pitch`, `Eye:: Left:: Blink` et `Mouth:: Shape` fonctionnent automatiquement. Utilisez **Intensité de l'expression** pour ajuster le mouvement et placez des images clés sur **Physique** pour relâcher ou redémarrer le mouvement secondaire.

La marionnette possède sa propre transformation. La position est un décalage par rapport au centre du canevas. La mise à l'échelle redessine le maillage à la résolution de sortie. Les détails fins dépendent toujours des textures du modèle.

L'aperçu peut afficher la pose de repos ou la dernière image résolue pendant l'exécution de la capture et de la simulation. L'éditeur met localement en cache les mouvements faciaux pour les réutiliser entre marionnettes. Recadrer la marionnette laisse la capture et la simulation intactes. L'exportation attend la pose demandée. Si la première capture échoue, vérifiez le serveur et le modèle, puis désactivez et réactivez le modificateur pour réessayer.

Avec la [CLI](cli.md), indiquez le modèle lors de l'ajout du modificateur. Remplacez le projet, l'ID du clip et le chemin du fichier par les vôtres. Supprimez `--dry-run` pour l'appliquer.

```sh
shrimply --project shot.shrimplydb clips add-modifier --item-id "$CLIP_ID" --modifier Inochi2D --index 0 --model /path/to/avatar.inx --dry-run
```

Pour contrôler directement les paramètres individuels du rig et les moteurs physiques, consultez [Inochi2D dans Ebi](../ebi/elements/media.md).

## Cartes de plan intégrées

Au-dessus de la pile de modificateurs, les plans visuels disposent de cartes fixes :

- Lecture contrôle la vitesse (fractions exactes ; les valeurs négatives lisent à l’envers),
  la limitation de cadence d’images (Native ou cadence personnalisée appliquée à la fois aux visuels et aux
  images clés) et le mode de répétition (Répéter, Ping-pong, Figer ou Vide).
- Stabilisation propose une stabilisation caméra L1 et MeshFlow (désactivée lorsqu’un
  flux vidéo à masque alpha est actif).
- Composition contrôle la visibilité, le suréchantillonnage, l’opacité, le mode de fusion et un
  masque alpha au niveau de la carte.
- Transformation et Flou de mouvement règlent la position, l’échelle, la rotation, le point d’ancrage,
  l’angle d’obturation, la phase et le nombre d’échantillons.

Les plans audio importés démarrent avec un modificateur Gain à 0 dB, sauf si un
[projet importé](interchange.md) spécifie un autre niveau. Vous pouvez le réordonner, le désactiver
ou le supprimer comme n’importe quel autre modificateur.

### Atténuation automatique du son

Sélectionnez le clip et réglez son **Rôle** dans **Lecture** ou, pour les générateurs et claviers, dans **Sortie**. Choisissez **Principal** pour la narration et **Arrière-plan** pour la musique. À la lecture et à l’exportation, le volume de fond baisse de 12 dB quand le son principal est audible. Il reste bas pendant les courtes pauses et remonte progressivement si le silence se prolonge.

La musique avec un nom d’artiste et une pochette ou un album avec numéro de piste passe en arrière-plan à l’importation. Les enregistrements, les fichiers identifiés comme parole et ceux dont les données sont insuffisantes restent au premier plan. Vous pouvez changer ce rôle à tout moment.

## Mise en cache du rendu

Plutôt qu’un menu proxy séparé, ajoutez un modificateur Cache à l’endroit de la pile visuelle
ou audio que vous souhaitez pré-rendre :

- Sur les plans visuels pixellisés, ajoutez Cache, choisissez un préréglage H.265 (Compact, Équilibré,
  Élevé ou Sans perte) puis cliquez sur **Précalculer** (ou **Recalculer** après des modifications en amont).
- Sur les plans audio, ajoutez Cache, choisissez Opus (Compact, Équilibré, Élevé) ou FLAC
  sans perte, puis cliquez sur **Précalculer** / **Recalculer**.

## Trois façons de masquer

| Approche | Mise en place | Usage typique |
| --- | --- | --- |
| Masque d’en-tête de carte | Cliquez sur l’icône Masque dans l’en-tête de Composition (sur sortie pixellisée) ou de toute carte de modificateur pixellisé autre que Cache. | Limiter l’opacité ou un effet unique (comme un flou ou un étalonnage) à un Rectangle, une Ellipse ou un Polygone tracé sur le canevas, avec réglages de contour progressif, d’arrondi et d’inversion. |
| Modificateur Masque de plan à plan | Ajoutez le modificateur pixellisé Masque, puis faites glisser son bouton **Source** depuis l’inspecteur vers un autre plan visuel sur la timeline. | Utiliser un texte animé, des formes, une vidéo ou une scène Ebi d’une autre piste comme cache alpha ou luminance en direct. |
| Segment Anything 2 | Ajoutez Segment Anything 2 (ou Remplissage transparent), placez des points de premier plan/d’arrière-plan ou un cadre sur le canevas d’aperçu, puis cliquez sur **Analyser**. | Suivre et isoler des sujets en mouvement sur plusieurs images vidéo via un [Serveur d’inférence](../servers/compute-server.md). |

## Catalogue des modificateurs

| Étape ou piste | Modificateurs |
| --- | --- |
| Scène 3D (`.obj`) | Sol, Lumière ponctuelle, Soleil, Objet 3D, Forme 3D, Texte 3D |
| Vecteur | Transformation, Opacité, Répétition, Tracé tremblant, Décalage de tracé (Peinture uniquement), TSV, Masque de texte (Texte uniquement) |
| Raster : transformation et limites | Transformation, Recadrage (pourcentage ou pixels), Quatre coins, Limites de texture, Échantillonnage, Distorsion d'objectif, Tremblement de caméra |
| Raster : couleur et tonalité | Correction colorimétrique, Étalonnage, Courbes de couleur, Transformation d'espace colorimétrique, LUT, Mélangeur de couches, Bichromie, Inverser, Postériser, Seuil, Tramage |
| Raster : flou, lueur et netteté | Flou gaussien, Flou directionnel, Flou radial, Flou de zoom, Flou bokeh, Effet maquette, Netteté, Lueur, Vignettage |
| Raster : éclairage | Reflet d'objectif, Traînées anamorphiques, Étoile lumineuse, Halation, Rayons lumineux, Fuites de lumière, Balayage lumineux |
| Raster : temps et réduction de bruit | Écho, Déplacement temporel, Réduction de bruit vidéo |
| Raster : incrustation, caches et mise en cache | Opacité, Incrustation couleur, Incrustation luminance, Masque, Segment Anything 2, Remplissage transparent, Contour alpha, Ombre portée, Cache |
| Raster : stylisation et déformation | Kuwahara, Mosaïque, Points, Demi-teintes, CRT, Bruit, Aberration chromatique, Détection de contours, Estampage, Érosion, Fisheye, Tourbillon, Renflement, Onde, Miroir, Kaléidoscope, Carte de déplacement, Déplacement turbulent, Glitch |
| Audio | Cache, Gain, Panoramique, Hauteur, Réduction de bruit (RNNoise / DeepFilterNet), Égaliseur 3 bandes, Filtre, Noise gate, Largeur stéréo, Trémolo, Bitcrusher, Chorus, Compresseur, Limiteur, Réverbération, Gros plan, Micro de téléphone, Écho, Distorsion, [Changement de voix](integrations/local-ai.md#speech-and-voice) |

Pour un zoom rapide aux bords colorés, ajoutez **Flou de zoom** et augmentez **Séparation des couleurs**. Déplacez **Centre** sur le point qui doit rester net. Pour ajouter des reflets à partir d'une source lumineuse, placez **Reflet d’objectif** par-dessus. **Traînées anamorphiques** et **Éclat en étoile** captent les zones lumineuses du clip. Augmentez **Seuil** pour isoler les hautes lumières les plus intenses.

Dans **Courbes de couleur**, choisissez un canal et faites glisser les points verticalement. RVB et les canaux de couleur individuels disposent de cinq niveaux d'entrée fixes. Les trois courbes de teinte comportent six points autour du cercle chromatique. Chaque canal conserve ses modifications lorsque vous passez à un autre. Animez des points individuels ou utilisez **Mélange** pour atténuer l'ensemble de la correction.

Pour piloter **Carte de déplacement** avec un autre clip, faites glisser **Source** sur ce clip dans la timeline. Le rouge contrôle le déplacement horizontal et le vert contrôle le déplacement vertical. Les zones gris moyen et transparentes laissent l'image inchangée. **Phase** fait pivoter la direction du déplacement. Effacez la source pour revenir à la carte procédurale.

Trois modificateurs utilisent les images précédentes du même clip, y compris les effets situés au-dessus d'eux dans la pile. Au début d'un clip, ils n'utilisent que les images disponibles.

- **Écho** fusionne des copies précédentes du clip. Réglez **Intervalle en images** pour la distance entre les copies et **Décroissance** pour la vitesse à laquelle la traînée s'estompe.
- **Déplacement temporel** parcourt les images précédentes à travers l'image. **Angle** contrôle la direction et **Images** limite le décalage.
- **Réduction du bruit vidéo** aligne jusqu'à quatre images précédentes et lisse les pixels voisins dans chaque image. Diminuez **Seuil** pour préserver davantage de détails. Réglez **Intensité temporelle** sur zéro pour un filtrage spatial uniquement. Le moteur de rendu de bureau utilise le flux optique. Le navigateur recherche le mouvement sur un rayon d'un pixel.

Chaque image supplémentaire consomme de la mémoire. Si une pile dépasse le budget du moteur de rendu, réduisez **Images** ou **Copies**, ou précalculez les effets précédents avec **Cache**.

## Images clés, courbes et expressions

Les propriétés animables de l’inspecteur disposent de boutons Images clés et Expression :

- Le graphe d’images clés édite les valeurs scalaires en mode RawValue, la vitesse spatiale ou colorimétrique
  en mode Speed et les choix discrets en mode Step, avec 73 préréglages d’accélération
  (Manim Smooth par défaut) et le copier-coller d’images clés avec <kbd>Ctrl+C</kbd> / <kbd>Ctrl+V</kbd>
  (<kbd>⌘C</kbd> / <kbd>⌘V</kbd>).
- Le bouton code à côté d’une propriété évalue une [expression Ebi](../ebi/expressions.md)
  à partir du `value` actuel de la propriété (comme `value + sin(t * 4) * 20`) et
  peut acheminer des signaux entre plans dans Signaux.

## Plans et outils Paint

La sélection d’un plan Paint (créé depuis **Ajouter → Ajouter un clip… → Peinture**) ajoute des outils de dessin
vectoriel à la barre gauche du panneau Aperçu :

| Outil | Raccourci | Action |
| --- | --- | --- |
| Plume | <kbd>B</kbd> | Trace des traits vectoriels (<kbd>[</kbd> / <kbd>]</kbd> redimensionne le pinceau ; les nuances choisissent une texture de pinceau). |
| Remplissage | <kbd>F</kbd> | Remplit les zones fermées. |
| Gomme | <kbd>E</kbd> | Efface des segments de traits. |
| Ajuster les points | Maintenir <kbd>Ctrl</kbd> | Modifie les points de contrôle des traits existants. |
| Transformation de traits | <kbd>T</kbd> | Déplace, met à l’échelle ou fait pivoter les traits sélectionnés. |
| Pelure d’oignon | −1 / +1 | Superpose les images Paint adjacentes pour l’animation image par image. |
