# Timeline

## Pistes

| Piste | Contient |
| --- | --- |
| Vidéo | Séquences vidéo, images, texte, formes, dessins Paint, scènes 3D et plans procéduraux. Les pistes supérieures s’affichent au-dessus des pistes inférieures. |
| Audio | Musique, dialogues, enregistrements et voix générée. |
| Sous-titres | Sous-titres synchronisés que vous pouvez incruster dans la vidéo ou [exporter séparément](export.md#captions-and-plain-text). |
| Commentaires | Notes de timeline codées par couleur, exclues de l’aperçu et de l’exportation. |

Cliquez sur <img class="action-icon" src="../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/value-increase-symbolic.svg" alt="Ajouter"> **Ajouter**
dans l’en-tête d’une piste (ou faites glisser des fichiers depuis votre gestionnaire de fichiers ou le chutier) pour placer
des médias à la tête de lecture. Lorsque plusieurs pistes du même type sont sélectionnées, le
fichier est ajouté sur chacune d’elles. Les éléments nouvellement créés s’arrêtent avant le plan suivant sur
cette piste.

Pour transformer des sous-titres en texte modifiable, sélectionnez un ou plusieurs sous-titres, faites un clic droit sur l'un d'eux et choisissez **Convertir en clips de texte**. Chaque sous-titre sélectionné est déplacé vers une nouvelle piste vidéo associée à sa piste source et conserve ses temps de début et de fin. Les sous-titres non sélectionnés restent en place.

Pour remplacer toute une piste de sous-titres, faites un clic droit sur son en-tête et choisissez **Convertir en piste vidéo**. Le texte converti apparaît dans la vidéo et n'est plus inclus dans les exports de sous-titres. Annuler restaure les sous-titres d'origine.

## Barre d’outils et modes de collision au glisser

La barre verticale tout à gauche de la timeline contrôle le magnétisme,
les outils de pointeur et le comportement lorsqu’un plan déplacé chevauche des plans existants :

| Groupe | Outil | Raccourci | Comportement |
| --- | --- | --- | --- |
| Magnétisme | Aimant | <kbd>N</kbd> | Aligne les déplacements, rognages et coupes sur la tête de lecture, les bords des plans, les cycles de répétition et les [temps détectés](#beat-detection). |
| Curseur | Pointeur | <kbd>V</kbd> | Sélectionne, déplace et rogne les plans (<kbd>Alt+X</kbd> bascule entre Pointeur et Couper). |
| Curseur | Couper | <kbd>C</kbd> | Cliquez sur un plan pour le scinder à cette image. |
| Mode de glissement | Écraser / Insérer | <kbd>Alt+O</kbd> | Rogne ou scinde les plans sous-jacents à l’endroit où vous déposez un plan. |
| Mode de glissement | Bloquer | <kbd>Alt+B</kbd> | Bloque les plans déplacés contre les plans voisins sur la même piste. |
| Mode de glissement | Nouvelle piste | <kbd>Alt+N</kbd> | Place les éléments en collision sur une nouvelle piste au lieu d’écraser. |

## Montage, groupes et séquences repliées

- Faites glisser le bord gauche ou droit d’un plan pour le rogner, appuyez sur <kbd>S</kbd> pour couper toutes
  les pistes à la tête de lecture (<kbd>Ctrl+K</kbd> / <kbd>⌘K</kbd> coupe uniquement les plans
  sélectionnés), ou appuyez sur <kbd>Q</kbd> et <kbd>W</kbd> pour rogner en propageant le début ou la fin du plan
  jusqu’à la tête de lecture.
- Sélectionnez des plans (ou cliquez sur un espace vide d’une piste) et appuyez sur <kbd>D</kbd> ou
  <kbd>Delete</kbd> pour supprimer ; utilisez <kbd>Shift+D</kbd> ou <kbd>Shift+Delete</kbd>
  pour supprimer avec propagation et combler l’espace. Sur ordinateur, faites un clic droit sur un plan audio et
  choisissez **Supprimer les silences** pour couper automatiquement les intervalles silencieux.
- Appuyez sur <kbd>Ctrl+G</kbd> / <kbd>⌘G</kbd> pour grouper des plans afin qu’ils se déplacent ensemble
  (<kbd>Ctrl+Shift+G</kbd> / <kbd>⌘⇧G</kbd> les dégroupe).
- Faites un clic droit sur les plans sélectionnés et choisissez **Replier la séquence** pour les imbriquer directement sur
  la timeline. Dans une séquence repliée dépliée, faites un clic droit pour ajouter des pistes en haut
  ou en bas, ressortir des plans ou choisir **Dissocier le dossier** pour détacher
  une copie indépendante.

## Détection de battements

Shrimply peut analyser les plans rythmiques et musicaux afin de tracer des lignes de mesure et de temps sur
la timeline pour un montage calé sur le rythme.

![Grille de détection de battements affichant des lignes de mesure vertes continues avec des points tous les quatre temps et des lignes de temps vertes en pointillés](../img/editor-beat-grid.svg)


### Activer le magnétisme sur les temps

Le magnétisme sur les temps combine l’analyse par plan et le magnétisme de la timeline :

1. Sélectionnez un plan audio issu d’un fichier et activez **Détection du rythme** dans
   l’onglet Effet de l’inspecteur (ou faites un clic droit sur le plan audio dans la timeline et
   choisissez **Activer la détection des temps**).
2. Activez l’Aimant (<kbd>N</kbd>) dans la barre d’outils.
3. Faites un clic droit sur l’en-tête à gauche de la règle temporelle pour ouvrir le menu de la Timeline.
   Vérifiez que **Afficher les battements** est activé (par défaut).

### Lire et effacer les marqueurs de temps

- Chaque 4e temps (une mesure) trace une ligne verte continue à travers les pistes avec un point vert
  sur le plan audio ; les temps intermédiaires tracent des lignes vertes en pointillés. En dézoomant,
  les lignes de temps disparaissent d’abord, puis les lignes de mesure aux zooms très larges.
- Les marqueurs suivent automatiquement la [vitesse de lecture](effects.md#built-in-clip-cards) du plan
  (y compris la lecture inversée) et le mode de répétition, tout en s’alignant sur la grille d’images
  du projet.
- Les plans sans pulsation régulière affichent *Aucun battement fiable détecté*. Les marqueurs de temps
  sont automatiques et ne peuvent pas être déplacés manuellement ; désactivez **Détection du rythme** sur
  le plan pour les effacer.

## Enregistrement et capture en direct

- Déplacez la tête de lecture jusqu'au point de départ et cliquez sur l'icône Enregistrer dans l'en-tête d'une piste vidéo ou audio. La lecture se poursuit pendant la capture et s'arrête automatiquement avant le clip suivant sur cette piste.
- Faites un clic droit sur l'icône Enregistrer d'une piste pour choisir entre les entrées microphone, **Enregistrement d'écran** (ordinateur) ou les entrées caméra (web).
- Choisissez **Ajouter → Ajouter un clip… → Vidéo en direct** ou **Microphone en direct** pour placer un emplacement de capture réutilisable sur la timeline et contrôler l'enregistrement depuis l'Inspecteur.
- Sur Android, sélectionnez un clip **Vidéo en direct** et choisissez une caméra dans **Entrée en direct**. Appuyez sur **Activer la caméra** pour un projet local ou sur **Partager la caméra avec le projet** pour un projet partagé. Autorisez l'accès à la caméra et appuyez sur **Enregistrer le clip**. La capture concerne uniquement la vidéo. Quitter l'éditeur arrête la caméra.

## Raccourcis clavier et préréglages

Appuyez sur <kbd>Ctrl+?</kbd> / <kbd>⌘?</kbd> (ou choisissez **Raccourcis** dans le
menu du projet) pour rechercher et personnaliser les raccourcis dans les neuf contextes, ou
importer et exporter des fichiers `shrimply-shortcuts.toml`. Le sélecteur de préréglages inclut
Shrimply (par défaut), Premiere Pro, DaVinci Resolve, Final Cut Pro, Kdenlive,
VEGAS Pro, CapCut, Windows et Bog.

| Raccourci par défaut | Action |
| --- | --- |
| <kbd>Space</kbd>, <kbd>K</kbd>, <kbd>L</kbd> | Lecture/Pause, Pause et Lecture avant (appuyez à nouveau sur <kbd>L</kbd> pour accélérer) |
| <kbd>Left</kbd> / <kbd>Right</kbd> (<kbd>Shift</kbd> pour ±5) | Avancer ou reculer d’1 image (ou de 5 images) |
| <kbd>Up</kbd> / <kbd>Down</kbd> | Aller au point de coupe précédent ou suivant |
| <kbd>S</kbd> / <kbd>Ctrl+K</kbd> (<kbd>⌘K</kbd>) | Couper toutes les pistes / couper les plans sélectionnés à la tête de lecture |
| <kbd>Q</kbd> / <kbd>W</kbd> | Rogner en propageant le début ou la fin du plan jusqu’à la tête de lecture |
| <kbd>D</kbd> / <kbd>Shift+D</kbd> | Supprimer la sélection ou l’espace vide / supprimer la sélection avec propagation |
| <kbd>Ctrl+D</kbd> (<kbd>⌘D</kbd>) / <kbd>Ctrl+R</kbd> (<kbd>⌘R</kbd>) | Dupliquer la sélection / modifier la vitesse du plan |
| <kbd>Ctrl+Shift+V</kbd> (<kbd>⌘⇧V</kbd>) | Remplacer les propriétés sur les plans sélectionnés |
| <kbd>Z</kbd> / <kbd>F11</kbd> (<kbd>⌘⌃F</kbd>) | Basculer le zoom de la timeline / l’aperçu plein écran |
