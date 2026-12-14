# Blender

Sur ordinateur, Shrimply utilise une copie de Blender installée localement pour lire et effectuer le rendu des fichiers `.blend`. Sur macOS, l’exécutable par défaut est `/Applications/Blender.app/Contents/MacOS/Blender`. Pour utiliser une autre installation ou configurer Blender sur d’autres plateformes, ouvrez le menu de l’application et choisissez Paramètres → Intégrations. Sous **Blender**, cliquez sur **Choisir…** et sélectionnez l’exécutable Blender. Shrimply vérifie l’exécutable sélectionné et le mémorise pour les projets futurs.

Blender lit directement les métadonnées du fichier, y compris pour les fichiers `.blend` compressés. L’installation de Blender configurée doit prendre en charge la version du fichier. L’importation signale une erreur si Blender ne peut pas ouvrir le fichier.

Après avoir sélectionné Blender, importez un fichier `.blend` sur une piste vidéo avec Ajouter → Importer un média…, ou faites-le glisser sur la timeline. Sélectionnez l’élément pour choisir sa scène, son calque de vue, sa caméra et ses paramètres d’aperçu dans l’inspecteur.

Les sources Blender nécessitent une approbation avant l’inspection des métadonnées ou le rendu. Consultez [Approbation des sources](../integrations.md#source-trust) pour les paramètres d’approbation des fichiers et dossiers.
