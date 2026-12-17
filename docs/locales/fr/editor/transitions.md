# Transitions

Les intros et outros animent le début ou la fin d’un seul plan (y compris au-dessus de pistes
inférieures ou sur fond transparent). Les transitions de coupe relient deux plans adjacents sur la même
piste.

![Faites glisser un coin supérieur vers l’intérieur pour une intro ou une outro. Cliquez sur le haut de la coupe pour ajouter une transition entre deux plans.](../img/editor-transitions.svg)

## Poignées et gestes sur la timeline

Déplacez le pointeur le long du bord supérieur d’un plan. Un réticule apparaît aux
coins et à la jonction de deux plans.

1. Faites glisser vers l’intérieur depuis le coin supérieur gauche pour une intro ou depuis le coin supérieur droit
   pour une outro. Déplacez la poignée pour ajuster la durée.
2. Pour ajouter une transition de coupe, cliquez en haut de la coupe où se touchent deux plans.
   Supprimez d’abord toute intro ou outro présente à cette coupe. Sur une coupe vide, glissez vers la gauche pour
   une outro ou vers la droite pour une intro.
3. Faites glisser l’une ou l’autre poignée extérieure pour redimensionner la transition de manière égale de chaque côté
   de la coupe. Faites glisser le bord supérieur entre les poignées pour déplacer la coupe.
4. Cliquez sur la zone grisée sous les poignées pour inspecter la transition.
   Ouvrez **Source** dans l’inspecteur pour lire un aperçu A/B isolé (affichant les cartes A
   et B, la relecture des traits, le morphing de texte ou les vu-mètres audio A/B).
5. Pour supprimer une transition, ramenez sa poignée au bord du plan ou à la coupe
   jusqu’à ce que la durée atteigne zéro. N’appuyez pas sur <kbd>Delete</kbd>,
   <kbd>Backspace</kbd> ou <kbd>D</kbd> lorsqu’une transition est sélectionnée, car
   les raccourcis de suppression suppriment le plan lui-même.

## Coupes de mouvement liées et dissociées

Six transitions visuelles de coupe (Panoramique filé, Zoom brutal, Rotation, Poussée rebondissante, Retournement et
Glitch) sont des préréglages de mouvement qui proposent un bouton **Lié** dans l’inspecteur :

- Lorsque Lié est activé (par défaut), les plans sortant et entrant partagent
  un mouvement et des courbes assortis.
- Désactivez Lié pour attribuer aux plans sortant et entrant des préréglages
  et courbes de mouvement différents (par exemple, faire sortir le plan en rotation tout en
  faisant entrer le suivant par rebond).
- Tant que Lié est désactivé, les menus Sortant et Entrant n’affichent que ces six
  préréglages de mouvement. Réactivez Lié pour revenir aux transitions standard telles que
  Fondu enchaîné ou Volet.

## Intros et outros visuelles

Les intros et outros sont disponibles sur tous les plans visuels sauf les éléments 3D (`OBJ` et
Gaussian Splatting), les sous-titres et les commentaires. Chaque extrémité d’un plan conserve ses
propres réglages.

| Plans | Types disponibles | Notes |
| --- | --- | --- |
| Tous les plans visuels | Fondu, Glissement, Glissement + Fondu, Fouetté, Chute, Montée, Pop, Zoom + Flou, Allumage TV / Extinction TV, Retournement, Glitch, Volet, Iris, Volet horloge, Zoom, Rotation, Flou, Pixellisation, Dissolution, Pli triangulaire, Origami, Volet traînées, Grille | Pop et Chute ajoutent un effet ressort ou rebond ; Fouetté ajoute un flou directionnel ; Zoom + Flou choisit un point focal ; Grille révèle par cercles, carrés, losanges ou hexagones (réglez Intensité de direction sur 0 % pour animer toutes les cellules ensemble). |
| Plans texte | Morphing | Anime lettre par lettre ou mot par mot. |
| Plans Paint | Dessin | Rejoue les traits avec des options de chevauchement, de minutage par longueur et d’apparition du remplissage. |
| Plans vectoriels (Texte, Forme, Paint, SVG, Image vectorisée) | Écrire / Effacer, Créer, Assemblage de facettes, Coalescence, Courant de contour, Réfraction douce, Résolution morphologique, Remplissage vivant, Diffusion inverse / Diffusion | Choisissez un ordre Séquentiel ou Simultané entre les tracés. |

## Transitions de coupe et fondus audio

| Catégorie | Types |
| --- | --- |
| Visuel : standard | Fondu enchaîné, Fondu vers couleur, Volet, Morphing, Iris, Volet horloge, Dissolution, Glissement, Poussée, Zoom |
| Visuel : préréglages de mouvement | Panoramique filé (direction, flou de mouvement), Zoom brutal (intensité), Rotation (angle), Poussée rebondissante (direction), Retournement (perspective), Glitch (intensité) |
| Audio : intro et outro | Fondu avec courbe d’interpolation au choix |
| Audio : transition de coupe | Puissance constante ou Linéaire |
