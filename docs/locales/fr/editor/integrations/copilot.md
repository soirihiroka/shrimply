# GitHub Copilot

Shrimply peut afficher les suggestions en ligne de GitHub Copilot lors de l’édition des [expressions de propriétés](../../ebi/expressions.md) et des fichiers `.ebi` dans l’onglet **Source** de l’inspecteur de clip. Sélectionnez **Aperçu** pour voir l’animation et **Source** pour revenir au code.

## Configuration

1. Ouvrez **Paramètres → Intégrations → GitHub Copilot**.
2. Si **Installer** s’affiche, sélectionnez-le pour télécharger le [serveur de langage GitHub Copilot](https://github.com/github/copilot-language-server-release#readme) autonome depuis npm. Shrimply vérifie le téléchargement et l’installe pour votre compte utilisateur. Vous pouvez ignorer cette étape si Shrimply trouve déjà `copilot-language-server` dans votre `PATH`.
3. Sélectionnez **Se connecter** et saisissez le code d’appareil affiché dans Shrimply sur la page GitHub qui s’ouvre.

L’installateur prend en charge Linux, macOS et Windows sur x64 et ARM64.
Il fonctionne sans que Node.js, npm ou Bun soient installés.

Shrimply restaure automatiquement une connexion enregistrée lors des lancements suivants.

## Suggestions en ligne

Utilisez le bouton à bascule **Suggestions intégrées** sous **GitHub Copilot** pour activer ou désactiver les suggestions tout en restant connecté. Lorsque cette option est activée, Shrimply partage l’expression active et le texte de référence Ebi pertinent, ou la source du fichier Ebi actif, avec GitHub Copilot.

Les suggestions s’affichent en fin de ligne :

- <kbd>Tab</kbd> : accepter la suggestion
- <kbd>Échap</kbd> : ignorer la suggestion
- <kbd>Ctrl+Maj+Espace</kbd> : demander une suggestion manuellement
