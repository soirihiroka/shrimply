# Adobe Premiere Pro

Ouvrez un projet Premiere Pro (`.prproj`) ou un ancien export XML Final Cut Pro 7
(`.xml`, racine `xmeml`). Pour le format XML, sélectionnez une séquence dans Premiere Pro et choisissez
**Fichier → Exporter → Final Cut Pro XML** (voir le
[guide d’exportation XML d’Adobe](https://helpx.adobe.com/premiere/desktop/render-and-export/export-files/export-a-project-as-a-final-cut-pro-xml-file.html)).
Les anciens exports `xmeml` provenant d’autres logiciels de montage, dont DaVinci Resolve, suivent les
mêmes règles de conversion. Consultez [Importation](../import.md#media-handling-on-import) pour la gestion des fichiers MKV et
WebM.

Seules les lignes **Pris en charge** et **Approximatif** ci-dessous sont converties ; tout
le reste est omis.

| Fonctionnalité Premiere Pro | Statut | Résultat |
| --- | --- | --- |
| Sélection de séquence | Approximatif | Seule la première séquence du fichier est importée. Exportez une séquence unique au format XML pour en choisir une autre. |
| Nom du projet, fréquence d’images et taille du canevas | Pris en charge | Récupérés depuis la séquence. Utilise la taille de canevas par défaut de Shrimply si les dimensions sont absentes. |
| Pistes vidéo et audio | Pris en charge | L’ordre des pistes et l’état activé/muet sont conservés. |
| Pistes stéréo éclatées (`.xml`) | Pris en charge | Les pistes de canaux stéréo appariées exportées par Premiere sont réassemblées en une seule piste. |
| Plans, coupes, espaces, rognages et activation des plans | Pris en charge | Les plans vidéo, image et audio liés à un fichier conservent leur plage sur la timeline, leurs rognages source, leur durée et leur état activé/muet. |
| Plans qui se chevauchent | Approximatif | Déplacés sur des pistes adjacentes. |
| Chemins des médias locaux | Pris en charge | Résolus depuis le projet ou le fichier XML. Le format natif `.prproj` se rabat également sur les chemins relatifs enregistrés lorsque le projet et les médias sont déplacés ensemble. Les fichiers hors ligne conservent leurs chemins pour être reliés ultérieurement. |
| Vitesse de lecture avant constante | Approximatif | Conservée dans le format natif `.prproj` ; omise dans `.xml`. |
| Transitions | Non importé | Deviennent des coupes franches. Le format `.xml` récupère les positions de coupe autour des transitions à partir de l’alignement des transitions. |
| Vitesse inversée, arrêts sur image et remappage temporel | Non importé | Omis. |
| Pistes de données et sous-titres | Non importé | Omis. |
| Séquences imbriquées et plans multicam | Non importé | Omis. |
| Générateurs, titres et graphismes | Non importé | Omis. |
| Effets, images clés, marqueurs et routage de mixage | Non importé | Omis. |
