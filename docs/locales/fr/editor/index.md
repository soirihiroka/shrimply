# Espace de travail

Créez un projet, définissez les dimensions du canevas et la fréquence d’images,
puis travaillez à travers quatre panneaux : l’Inspecteur à gauche, l’Aperçu au
centre, les Oscilloscopes (Scopes) à droite et la Timeline en bas.

![Espace de travail de Shrimply avec le menu de la timeline à gauche de la règle temporelle et le moniteur audio à droite](../img/editor-workspace-scopes.svg)

## Contrôles de la barre d’en-tête

- Affichez ou masquez l’Inspecteur à gauche (<kbd>Ctrl+1</kbd> / <kbd>⌘1</kbd>),
  la Timeline en bas (<kbd>Ctrl+2</kbd> / <kbd>⌘2</kbd>) et le panneau
  Oscilloscopes à droite à l’aide des trois boutons de panneau dans la barre
  d’en-tête.
- Cliquez sur le nom du projet pour le renommer, sur l’icône des curseurs pour
  les Paramètres du projet (Paramètres, Infos et Historique), sur **Exporter**
  (<kbd>Ctrl+E</kbd> / <kbd>⌘E</kbd>) pour effectuer le rendu, ou sur l’icône de
  menu pour les **Paramètres** de l’application (<kbd>Ctrl+,</kbd> /
  <kbd>⌘,</kbd>) et les **Raccourcis** (<kbd>Ctrl+?</kbd> / <kbd>⌘?</kbd>).

## Inspecteur, Chutier et Source

Le panneau de gauche adapte ses onglets à votre sélection actuelle :

| Sélection | Onglets affichés | Rôle |
| --- | --- | --- |
| Aucune sélection | Chutier | Rechercher les fichiers du projet, cliquer sur **+** (Importer un fichier… ou Nouveau fichier Ebi), glisser des ressources sur les pistes et gérer la synchronisation avec le [Serveur de projet](../servers/project-server.md). |
| Plan vidéo ou audio | Effet, Source | Régler la lecture, les transformations et les [modificateurs](effects.md) dans Effet, ou parcourir le média source non rogné sur sa propre horloge dans Source sans déplacer la tête de lecture de la timeline. Cliquez sur Infos (ⓘ) pour les détails des flux. |
| [Plan Ebi](media.md#ebi-clips) | Effet, Source (Source / Aperçu) | Effet affiche les entrées [`reflect(...)`](../ebi/variables.md#reflected-inputs) et les connexions Signaux ; Source bascule entre l’éditeur de code Ebi intégré et un aperçu isolé de la scène. |
| [Plan de sous-titres](media.md#captions) | Texte, Effet, Source | Modifier le texte et le sens d’écriture dans Texte, ou activer les surcharges de Mise en page et d’Apparence dans Effet. |
| [Transition](transitions.md) | Effet, Source | Choisir le type de transition et sa courbe dans Effet, ou lire une démonstration A/B dans Source. |
| Piste ou Commentaire | Piste / Inspecter, ou Commentaire | Activer ou désactiver des pistes, définir la langue d’une piste de sous-titres ou modifier des notes sur la timeline. |

## Barre d’outils d’aperçu

Le long du bord gauche du canevas d’Aperçu :

- Cliquez sur l’indicateur FPS en direct pour ouvrir l’inspecteur de
  performances (temps par image, Effacer et Copier JSON).
- Activez ou désactivez les repères de zone de sécurité et d’alignement
  (molette pour zoomer le canevas, glisser avec le bouton central pour déplacer,
  clic central pour ajuster à la vue).
- Lorsqu’un [Serveur d’inférence](../servers/compute-server.md) fournit l’OCR,
  mettez la lecture en pause et cliquez sur Sélection de texte pour surligner et
  copier du texte directement depuis l’image vidéo rendue.
- La sélection d’un [plan de dessin](effects.md#paint-clips-and-tools) ajoute
  les outils de dessin vectoriel et de pelure d’oignon à cette même barre.

## Oscilloscopes et moniteur audio

Oscilloscopes (Scopes) est le panneau d’analyse de droite, distinct de
l’Inspecteur. Mettre le focus sur un plan bascule automatiquement Oscilloscopes
vers la vue par défaut pour ce type de plan, et le menu supérieur vous permet de
choisir un autre mode à tout moment :

| Plan ciblé | Mode par défaut | Modes disponibles dans le menu déroulant |
| --- | --- | --- |
| Plan vidéo ou aucune sélection | Forme d’onde | Forme d’onde et Parade RVB (oscilloscopes couleur GPU en direct de l’image composée). |
| Plan audio | Spectrogramme | Spectrogramme, Spectre de fréquences, Forme d’onde stéréo (Gauche et Droite), Forme d’onde et Parade RVB. |
| Plan Ebi | Arbre d’éléments Ebi | Arbre d’éléments en direct en haut et propriétés de style/mise en page calculées en bas, avec un bouton de sélection d’élément sur le canevas (ainsi que Forme d’onde et Parade RVB). |

### Vumètre audio en direct

Faites un clic droit sur l’en-tête à gauche de la règle temporelle pour ouvrir
le menu de la timeline. Activez **Afficher le moniteur audio** pour voir les
niveaux de crête stéréo en dB sur le bord droit de la timeline.
