# Documentation de Shrimply

## Éditeur

<span id="run-shrimply"></span><span id="create-a-project"></span><span id="open-a-project"></span>
- [Installation](editor/install.md) : installez avec Flatpak sur [Linux](editor/linux.md), Homebrew sur [macOS](editor/macos.md), WinGet sur [Windows](editor/windows.md), Obtainium sur [Android](editor/android.md), ou essayez la version [Web](editor/web.md) expérimentale sur [shrimply.pages.dev/editor](https://shrimply.pages.dev/editor/) (non recommandée pour un travail réel).
- [Espace de travail](editor/index.md) : aperçu, Inspecteur, Chutier, scopes contextuels et contrôle des niveaux audio.
- [Médias](editor/media.md) : formats pris en charge, remuxage MKV/WebM, clips Krita, Ebi et 3D, et sous-titres.
- <span id="build-a-timeline"></span>[Timeline](editor/timeline.md) : pistes, barre d’outils, modes de déplacement des clips, magnétisme sur le rythme, enregistrement et préréglages de raccourcis.
- [Transitions](editor/transitions.md) : poignées supérieures, jonctions de coupe, coupes de mouvement dissociées et aperçus Source A/B.
- [Modificateurs](editor/effects.md) : étapes vectorielles et matricielles, masquage, précalcul du cache, images clés et outils de peinture.
- <span id="save-and-export"></span>[Exportation](editor/export.md), [Échange de timelines](editor/interchange.md), [Intégrations](editor/integrations.md) (dont [IA locale](editor/integrations/local-ai.md) et [Google AI](editor/integrations/google-ai.md)) et [CLI](editor/cli.md).

## Ebi

Ebi (Expression-based Interpreter) est le langage de Shrimply pour le motion
design procédural et les expressions de propriétés.

- [Démarrage rapide](ebi/quickstart.md) et [Syntaxe](ebi/syntax.md) : [Variables](ebi/variables.md), [Fonctions](ebi/functions.md) et [Types de données](ebi/types.md).
- [Mise en page](ebi/layout.md) : conteneurs flexibles, utilitaires de style, défilement, [Texte](ebi/layout/text.md), [Code](ebi/code.md) et [Mathématiques](ebi/layout/tex.md).
- [Couleurs et dégradés](ebi/graphics.md) : mélange perceptuel des couleurs, dégradés linéaires, [Matériaux et effets](ebi/graphics/materials-and-effects.md), [Textures](ebi/graphics/textures.md) et [Shaders](ebi/graphics/shaders.md).
- [Éléments](ebi/elements.md) et [Graphiques](ebi/charts.md) : tracés, icônes, images, vidéo, caméras 2D et 3D, et courbes.
- [Animation](ebi/animation.md), [Expressions de propriétés](ebi/expressions.md), [CLI Ebi](ebi/cli.md) et [Configuration de l’éditeur](ebi/editor-setup.md).

## Serveurs

- [Serveurs](servers/index.md) : quand déployer un serveur de collaboration ou d’inférence.
- [Serveur de projets](servers/project-server.md) : projets partagés, historique des révisions, médias synchronisés et relais de capture en direct.
- [Serveur de calcul](servers/compute-server.md) : reconnaissance vocale, OCR, segmentation SAM 2, suivi de caméra 3D et génération vidéo.

## Projet

[Contribuer](contributing.md) · [Licences](licenses.md)
