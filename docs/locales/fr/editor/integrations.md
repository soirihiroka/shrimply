# Intégrations

Configurez les applications externes, les moteurs d'IA, les décodeurs RAW caméra et la complétion de code dans **Paramètres → Intégrations** (pour installer `shrimply` et `ebi` dans votre `PATH`, consultez [CLI](cli.md)) :

- [Coller des liens média](media.md#pasting-media-links) vous permet d'importer depuis YouTube et X avec yt-dlp, ou d'importer un lien direct vers un fichier Pixabay.
- [Blender](integrations/blender.md) : effectuez le rendu de scènes `.blend` directement sur les pistes vidéo et choisissez les scènes, couches de vue et caméras dans l'Inspecteur (projets locaux sur ordinateur uniquement ; non compatible avec [Project Server](../servers/project-server.md)).
- [Manim](integrations/manim.md) : exécutez des scènes Python ManimGL sur la timeline et exposez leurs paramètres sous forme de contrôles dans l'Inspecteur (projets locaux sur ordinateur uniquement ; non compatible avec [Project Server](../servers/project-server.md)).
- [Codecs non libres](integrations/nonfree-codecs.md) : décodez les clips RED R3D (`.r3d`) et Blackmagic RAW (`.braw`) sur ordinateur.
- [IA locale](integrations/local-ai.md) : transcription et synthèse vocale, conversion de voix, génération vidéo et audio, segmentation SAM 2, suivi de caméra 3D et OCR d'aperçu via un [Serveur d'inférence](../servers/compute-server.md) auto-hébergé.
- [Google AI](integrations/google-ai.md) : génération vidéo et audio dans le cloud à l'aide d'une clé API Google AI.
- [GitHub Copilot](integrations/copilot.md) : complétions en ligne pour les [expressions de propriétés](../ebi/expressions.md) et les fichiers `.ebi` dans l'éditeur Source.

## Confiance des sources

Les fichiers Blender et Manim exécutent du code sous votre compte utilisateur ; Shrimply demande donc une approbation avant d’inspecter ou d’effectuer le rendu d’un chemin non approuvé :

- **Faire confiance à N fichiers** approuve ces chemins de fichiers exacts lors des modifications futures.
- **Faire confiance à N dossiers** approuve tout ce qui se trouve dans ces dossiers, y compris les fichiers nouvellement créés.

Les approbations sont enregistrées dans **Paramètres → Confiance** (Sources de confiance), et non dans les fichiers de projet `.shrimplydb` ; déplacer un fichier hors d’un chemin approuvé déclenche de nouveau la demande. La confiance s’applique à tout ce que ce fichier importe ou exécute. Il ne s’agit pas d’un bac à sable : n’approuvez que des fichiers que vous contrôlez ou auxquels vous faites confiance.

Les scènes [Ebi](../ebi/quickstart.md) (`.ebi`) s’exécutent dans l’interpréteur borné d’Ebi sans exécuter de programmes externes.
