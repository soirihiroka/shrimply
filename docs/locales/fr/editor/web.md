# Web (Expérimental)

L’éditeur web est expérimental et n’est pas recommandé pour un travail réel. Utilisez une version native pour vos vrais projets.

## Configuration requise

- Un navigateur de bureau prenant en charge WebGPU, WebCodecs et l’accélération matérielle activée (comme Chrome ou Edge).

## Ouvrir dans le navigateur

Ouvrez [shrimply.pages.dev/editor](https://shrimply.pages.dev/editor/) (Tumbleweed) ou [dev.shrimply.pages.dev/editor](https://dev.shrimply.pages.dev/editor/) (Dev) pour essayer Shrimply dans votre navigateur sans rien installer.

Pour privilégier un GPU dédié ou intégré sur un système multi-GPU, ouvrez **Paramètres → Performances**, modifiez la préférence d’alimentation WebGPU (Hautes performances, Par défaut du navigateur ou Basse consommation), puis rechargez l’onglet.

## Enregistrer des projets

- **Ce navigateur** (par défaut) conserve les projets dans votre profil de navigateur actuel afin que vous puissiez les rouvrir lors de visites ultérieures. Effacer les données de site supprime les projets enregistrés dans le navigateur.
- **Fichier local** lit et écrit un fichier `.shrimp` sur le disque dans les navigateurs prenant en charge l’accès natif aux fichiers.
- **Serveur de projets** ouvre les projets partagés lorsque vous êtes connecté à un [Serveur de projets](../servers/project-server.md) dans **Paramètres → Serveurs → Serveurs de projets**.

Choisissez **Enregistrer sous** pour télécharger une copie de sauvegarde `.shrimp` sur le disque, et conservez vos fichiers médias sources afin de pouvoir les relier si vous changez de navigateur ou de machine.

## Fonctionnalités réservées à la version de bureau

- Les outils de processus externes ([Blender](integrations/blender.md), [Manim](integrations/manim.md), [Codecs non libres](integrations/nonfree-codecs.md), [GitHub Copilot](integrations/copilot.md), [CLI](cli.md) et **Supprimer les silences**) nécessitent une installation de bureau.
- Les encodeurs vidéo WebCodecs du navigateur n’exportent pas les pistes vidéo transparentes (utilisez GIF ou APNG pour la transparence, ou exportez sur la version de bureau).
