# Modificateurs

Les modificateurs changent l’apparence ou le son d’un plan. Sélectionnez un plan et ouvrez **Effet**
dans l’inspecteur pour ajouter un modificateur et ajuster ses paramètres.

## Comment les modificateurs se combinent

Chaque modificateur agit sur le résultat de celui qui se trouve au-dessus. Pour créer un arrière-plan
pour un titre, utilisez **Correction colorimétrique** afin de réhausser les tons chauds d’un coucher de soleil,
**Recadrage** pour cadrer le soleil et **Flou gaussien** pour adoucir les détails derrière
le texte.

![Le même coucher de soleil à chaque étape, du plan brut aux couleurs plus chaudes, puis un recadrage carré et un flou doux.](../img/editor-modifier-stages.svg)

Les modificateurs disponibles dépendent du plan et des effets déjà appliqués.
**Vectoriser** convertit une image en tracés pour les effets vectoriels et les
[transitions](transitions.md#visual-intros-and-outros). **Pixelliser** convertit
des contenus tels que des formes ou des scènes 3D en pixels pour des effets comme le flou.

Pour réutiliser un effet, choisissez **Copier** sur sa carte, puis **Coller les modificateurs** sur
le plan cible. **Remplacer les propriétés** (<kbd>Ctrl+Shift+V</kbd> / <kbd>⌘⇧V</kbd>)
remplace toutes les propriétés et tous les modificateurs du plan cible.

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

## Mise en cache du rendu

Plutôt qu’un menu proxy séparé, ajoutez un modificateur Cache à l’endroit de la pile visuelle
ou audio que vous souhaitez pré-rendre :

- Sur les plans visuels pixellisés, ajoutez Cache, choisissez un préréglage H.265 (Compact, Équilibré,
  Élevé ou Sans perte) puis cliquez sur **Cuire** (ou **Recuire** après des modifications en amont).
- Sur les plans audio, ajoutez Cache, choisissez Opus (Compact, Équilibré, Élevé) ou FLAC
  sans perte, puis cliquez sur **Cuire** / **Recuire**.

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
| Vecteur | Transformation, Opacité, Répéter, Tracé tremblant, Décalage de tracé (Paint uniquement), HSV, Masque de texte (Texte uniquement) |
| Pixellisé : transformation et limites | Transformation, Recadrage (pourcentage ou pixels), Quatre coins, Limites de texture, Échantillonnage, Distorsion d’objectif |
| Pixellisé : couleur et tonalité | Correction colorimétrique, Étalonnage, Mélangeur de couches, Bichromie, Inverser, Postériser, Seuil, Tramage |
| Pixellisé : flou, lueur et netteté | Flou gaussien, Flou directionnel, Flou radial, Flou zoom, Netteté, Lueur, Vignettage |
| Pixellisé : incrustation, caches et cache de rendu | Opacité, Incrustation couleur, Incrustation luminance, Masque, Segment Anything 2, Remplissage transparent, Contour alpha, Ombre portée, Cache |
| Pixellisé : stylisation et déformation | Kuwahara, Mosaïque, Demi-teinte, CRT, Bruit, Aberration chromatique, Détection de contours, Relief, Érosion, Fisheye, Tourbillon, Renflement, Onde, Miroir, Kaléidoscope, Carte de déplacement |
| Audio | Cache, Gain, Panoramique, Hauteur, Débruitage (RNNoise / DeepFilterNet), EQ 3 bandes, Filtre, Noise gate, Largeur stéréo, Trémolo, Bitcrusher, Chorus, Compresseur, Limiteur, Réverbération, Proximité, Micro téléphone, Écho, Distorsion, [Changement de voix](integrations/local-ai.md#speech-and-voice) |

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

La sélection d’un plan Paint (créé depuis **Ajouter → Ajouter un plan… → Paint**) ajoute des outils de dessin
vectoriel à la barre gauche du panneau Aperçu :

| Outil | Raccourci | Action |
| --- | --- | --- |
| Plume | <kbd>B</kbd> | Trace des traits vectoriels (<kbd>[</kbd> / <kbd>]</kbd> redimensionne le pinceau ; les nuances choisissent une texture de pinceau). |
| Remplissage | <kbd>F</kbd> | Remplit les zones fermées. |
| Gomme | <kbd>E</kbd> | Efface des segments de traits. |
| Ajuster les points | Maintenir <kbd>Ctrl</kbd> | Modifie les points de contrôle des traits existants. |
| Transformation de traits | <kbd>T</kbd> | Déplace, met à l’échelle ou fait pivoter les traits sélectionnés. |
| Pelure d’oignon | −1 / +1 | Superpose les images Paint adjacentes pour l’animation image par image. |
