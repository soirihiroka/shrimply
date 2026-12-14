# Intégrations

Shrimply s’intègre avec des applications externes, des codecs et des outils de développement
configurés sous **Paramètres → Intégrations** :

- **[Blender](integrations/blender.md)** — effectuez le rendu de scènes `.blend` directement sur la timeline.
- **[Manim](integrations/manim.md)** — exécutez des scènes Python ManimGL et exposez leurs paramètres dans l’inspecteur.
- **[Codecs non libres](integrations/nonfree-codecs.md)** — décodez des plans Blackmagic RAW (`.braw`) et RED (`.r3d`).
- **[GitHub Copilot](integrations/copilot.md)** — obtenez des suggestions en ligne pour les expressions de propriété et les fichiers Ebi autonomes dans l’onglet Code.
- **[CLI](cli.md)** — installez les commandes `shrimply` et `ebi` dans votre `PATH`.

## Confiance des sources

Les fichiers Blender et Manim peuvent exécuter du code arbitraire sous votre compte utilisateur.
Shrimply vous demande confirmation avant d’inspecter ou de rendre un fichier que vous n’avez pas approuvé.
Les choix sont **Annuler**, **Faire confiance à N fichiers** et **Faire confiance à N dossiers**.

- **Faire confiance à N fichiers** couvre les modifications ultérieures à ces emplacements exacts.
- **Faire confiance à N dossiers** couvre tout ce qui se trouve dans ces dossiers, y compris les nouveaux fichiers.

Les approbations sont enregistrées dans **Paramètres → Sources de confiance**, et non dans le fichier
du projet. Déplacer un fichier hors d’un chemin approuvé déclenche de nouveau l’invite de confirmation.

La confiance s’étend à tout ce que ce fichier importe ou exécute — il ne s’agit pas d’un bac à sable.
N’approuvez que des fichiers que vous contrôlez ou dont vous faites confiance aux auteurs.

Les scènes [Ebi](../ebi/quickstart.md) (`.ebi`) s’exécutent dans le compilateur borné d’Ebi
et n’exécutent pas de programmes externes arbitraires.
