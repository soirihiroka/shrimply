# Blender

Sur ordinateur, Shrimply utilise une installation locale de Blender pour inspecter et effectuer le rendu des fichiers `.blend` directement sur la timeline. Les sources Blender nécessitent une approbation avant toute inspection ou tout rendu ; consultez [Confiance des sources](../integrations.md#source-trust).

## Configuration

Sur macOS, Shrimply vérifie `/Applications/Blender.app/Contents/MacOS/Blender` par défaut. Pour choisir une autre installation (ou configurer Blender sur Linux et Windows), ouvrez **Paramètres → Intégrations**, cliquez sur **Choisir…** sous Blender et sélectionnez l’exécutable Blender. La version de Blender sélectionnée doit prendre en charge votre fichier `.blend` (y compris les fichiers `.blend` compressés).

## Utiliser une scène sur la timeline

Faites glisser un fichier `.blend` sur une piste vidéo ou choisissez **Ajouter → Importer un média…**. Sélectionnez le plan pour choisir sa scène, son calque de vue, sa caméra et ses paramètres d’aperçu dans l’Inspecteur.
