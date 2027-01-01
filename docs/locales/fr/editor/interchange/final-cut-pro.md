# Final Cut Pro

Shrimply importe et exporte le format XML Final Cut Pro (`.fcpxml`), et ouvre
également les paquets `.fcpxmld` (sélectionnez `Info.fcpxml` à l’intérieur du
paquet si votre sélecteur de fichiers l’ouvre comme un dossier). Dans Final Cut
Pro, activez la timeline et choisissez **Fichier → Exporter XML**. Pour
l’ancien format Final Cut Pro 7 XML (`.xml`, racine `xmeml`), consultez
[Adobe Premiere Pro](premiere.md). Consultez
[Échange de timelines](../interchange.md#media-handling) pour la gestion des
chemins de médias et des fichiers MKV/WebM.

Seules les lignes **Pris en charge** et **Approximatif** sont transférées ;
tout le reste est omis.

| Fonctionnalité Final Cut Pro | Importation | Exportation | Notes |
| --- | --- | --- | --- |
| Sélection du projet | Approximatif | Pris en charge | L’importation lit la première timeline de projet ; l’exportation écrit la timeline Shrimply active. |
| Nom du projet, taille du canevas et fréquence d’images | Pris en charge | Pris en charge | Toute fréquence d’images rationnelle est prise en charge dans les deux sens. |
| Scénarios, clips connectés, voies et espaces | Pris en charge | Pris en charge | Scénario principal/secondaire, voies connectées et espaces s’alignent sur la grille d’images. |
| Clips vidéo, d’image fixe et audio | Pris en charge | Pris en charge | Les clips basés sur des fichiers conservent rognages, coupes décalées, sélection de flux (`srcID`), état activé et chemins des médias locaux. À l’importation, les proxys servent de solution de repli si les médias d’origine sont absents. |
| Clips composés, synchronisés, multicam et auditions | Approximatif | Approximatif | À l’importation, les clips composés/synchronisés sont aplatis, les clips multicam utilisent l’angle sélectionné et les auditions utilisent le clip actif. À l’exportation, les séquences repliées deviennent des éléments composés `<ref-clip>` dans `<media>`. |
| Conformation spatiale, transformation et recadrage | Approximatif | Approximatif | Échelle, position, ancrage, rotation et recadrage (`adjust-crop`) sont transférés avec courbes `<keyframeAnimation>` dans les deux sens. |
| Opacité et modes de fusion | Pris en charge | Pris en charge | L’opacité statique et par images clés (`adjust-blend`) ainsi que tous les modes de fusion standard sont transférés dans les deux sens. |
| Recalage temporel (`timeMap`, `conform-rate`) | Approximatif | Approximatif | La vitesse constante, la lecture inversée et l’arrêt sur image sont transférés nativement ; les rampes de vitesse variables sont converties en images clés de vitesse en paliers à l’importation et en points `<timeMap>` échantillonnés à l’exportation. |
| Transitions (`<transition>`) | Approximatif | Approximatif | Les transitions de coupe et les fondus de bord vidéo sont transférés sur les scénarios (`<spine>`) ; les types de transition reconnus sont mappés par nom. |
| Volume audio, fondus et panoramique | Approximatif | Approximatif | Le volume en dB statique et par images clés (`adjust-volume`), `fadeIn`/`fadeOut` et `adjust-panner` statique/par images clés sont transférés dans les deux sens. |
| Filtres vidéo et audio courants | Approximatif | Approximatif | Les modificateurs reconnus (flou, netteté, vignettage, inverser, lueur, incrustation couleur/luminance, réglages colorimétriques/étalonnage, LUT, miroir, pixellisation, postérisation, seuil, relief, détection de contours, distorsion d’objectif, grain de film, ombre portée, EQ, filtre passe-bas/haut, hauteur, compresseur, limiteur, noise gate, écho, chorus, trémolo, réverbération, distorsion, sonie) sont transférés comme effets `<filter-video>` / `<filter-audio>` avec paramètres par images clés. Les effets non reconnus et modèles Motion sont omis. |
| Générateurs de couleur unie, de barres et de bruit | Approximatif | Approximatif | Couleur unie, Barres de couleur SMPTE / Mire de test et Bruit blanc sont transférés comme clips générateurs `<video>`. |
| Titres | Approximatif | Approximatif | Le texte modifiable, la police, la taille, la couleur, le gras/italique, l’alignement et les réglages visuels sont transférés via `<title>`. |
| Sous-titres | Approximatif | Approximatif | Les pistes de sous-titres sont transférées comme éléments `<caption>` avec minutage, texte et rôle de langue. |
| Marqueurs et marqueurs de chapitre | Approximatif | Approximatif | Les marqueurs de clip s’attachent aux clips ; les commentaires de timeline sont transférés comme éléments `<marker>` sur le scénario principal. |
