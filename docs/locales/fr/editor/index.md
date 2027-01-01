# Espace de travail

Créez un projet, définissez les dimensions du canevas et la fréquence d’images,
puis travaillez à travers quatre panneaux : l’Inspecteur à gauche, l’Aperçu au
centre, les Oscilloscopes (Scopes) à droite et la Timeline en bas.

![Espace de travail de Shrimply avec le menu de la timeline à gauche de la règle temporelle et le moniteur audio à droite](../img/editor-workspace-scopes.svg)

Sur ordinateur, choisissez un nouveau fichier `.shrimplydb` pour chaque projet. Cette base de données contient la timeline, les fichiers du projet, les références média, les montages, les branches et les points de contrôle. Conservez les médias d'origine. Fermez toutes les sessions avant de copier la base de données afin que les écritures en attente dans son journal soient bien enregistrées dans le fichier du projet.

Ouvrez **Paramètres du projet → Historique** pour consulter le [graphe des branches](../servers/project-server.md#shared-projects-and-version-history). **Passer à cette version** permet de repartir de n'importe quelle révision. La première modification crée une branche. **Définir par défaut** change la branche qui s'ouvrira la prochaine fois. Choisissez **Créer un point de contrôle…** sur n'importe quelle révision pour regrouper les modifications depuis le point de contrôle précédent. L'ajout d'un point de contrôle antérieur scinde automatiquement le groupe. Les **Étiquettes** de projet permettent d'organiser les projets dans le lanceur.

Utilisez **Enregistrer sous…** pour choisir un format. Un nouveau fichier `.shrimplydb` ouvre une copie contenant toutes les branches locales, révisions et points de contrôle. Choisissez un nouveau nom de fichier et gardez les médias d'origine accessibles. Un instantané `.shrimp` ne contient que la révision actuelle et vous laisse sur la branche ouverte. L'ouverture d'un instantané importe une nouvelle base de données sans modifier le fichier d'origine.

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

Le panneau **Scopes** se trouve à droite du lecteur. Choisissez un onglet en haut ou ouvrez **…** pour afficher les onglets qui ne tiennent pas dans l'espace disponible. Faites glisser le séparateur du panneau pour faire de la place à davantage d'onglets. La sélection d'un clip ouvre son affichage par défaut, sauf si la Console est active.

| Clip ciblé | Onglet par défaut | Autres onglets d'analyse |
| --- | --- | --- |
| Clip vidéo ou aucune sélection | Forme d'onde | Parade RVB |
| Clip audio | Spectrogramme | Spectre de fréquences, Forme d'onde stéréo, Forme d'onde, Parade RVB |
| Clip Ebi | Éléments | Forme d'onde, Parade RVB |

Pour les clips Ebi, sélectionnez un élément dans l'arborescence ou utilisez le bouton pointeur pour le choisir dans l'aperçu. Le panneau inférieur affiche les propriétés de l'élément sélectionné.

**Console** affiche les messages de journal récents de l'éditeur en cours d'exécution. Faites défiler vers le haut pour mettre en pause le défilement automatique et revenez en bas pour suivre les nouveaux messages. **Copier** copie l'historique affiché. **Effacer** efface cet historique.

### Vumètre audio en direct

Faites un clic droit sur l’en-tête à gauche de la règle temporelle pour ouvrir
le menu de la timeline. Activez **Afficher le moniteur audio** pour voir les
niveaux de crête stéréo en dB sur le bord droit de la timeline.
