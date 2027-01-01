# Serveur de projets

Hébergez des projets Shrimply partagés, l’historique des révisions, les médias
synchronisés et les sessions de capture en direct sur une machine locale ou
distante (port par défaut `27486`).

## Exécution avec Docker Compose

Créez `project-server.env` avec vos identifiants (ce compte accède à tous les
projets du serveur) :

```dotenv
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

Enregistrez `compose.yaml` à côté de `project-server.env` et démarrez le
conteneur avec `docker compose up -d` :

```docker-compose
services:
  shrimply-project-server:
    image: ghcr.io/soirihiroka/shrimply-project:tumbleweed
    restart: unless-stopped
    env_file:
      - project-server.env
    ports:
      - "127.0.0.1:27486:27486"
    volumes:
      - shrimply-projects:/data

volumes:
  shrimply-projects:
```

Cette configuration écoute sur `127.0.0.1:27486` pour un accès local ou via un
proxy inverse. Pour un accès LAN direct avec découverte DNS-SD automatique,
remplacez `ports` par `network_mode: host` et définissez
`SHRIMPLY_PROJECT_SERVER_NAME` afin que Docker n’annonce pas l’ID du conteneur.

## Connecter Shrimply

1. Ouvrez **Paramètres → Serveurs → Serveurs de projets**, ajoutez l’URL du
   serveur (par exemple `http://127.0.0.1:27486`) et connectez-vous, ou exécutez
   `shrimply project login` depuis la [CLI](../editor/cli.md). Les noms d’hôte
   nus essaient d’abord HTTPS, puis HTTP sur le port `27486`.
2. Choisissez le serveur sous **Emplacement** lors de la création d’un nouveau
   projet, ou ouvrez un projet partagé existant depuis le lanceur.

Derrière un proxy inverse, terminez HTTPS et transférez `GET /v1`,
`/shrimply.project.v4.ProjectSignIn/*` et
`/shrimply.project.v4.ProjectService/*` en HTTP/2 en clair, en supprimant tout
préfixe de chemin d’URL.

## Projets partagés et historique des versions

Les bases de données locales et les projets partagés utilisent le même graphe d'historique. Ouvrez **Paramètres du projet → Historique** dans l'éditeur ou **Propriétés → Historique** dans le lanceur. Le graphe affiche toutes les branches, de la révision la plus récente à la plus ancienne. Chaque point représente une révision. Suivez une ligne colorée vers le bas pour voir où une branche a commencé. **HEAD** marque la branche ouverte et une étoile marque la branche par défaut.

Sélectionnez une révision pour afficher sa description et les modifications par rapport à son parent sous le graphe. Chaque propriété modifiée affiche l'ancienne et la nouvelle valeur côte à côte, par exemple **Largeur du canevas** 1920 → 1080. Sélectionnez une branche ou un point de contrôle dans la barre latérale pour y accéder directement. Faites un clic droit sur une ligne ou ouvrez le menu **⋮** pour agir sur cette révision. **Comparer à partir d'ici** utilise la révision sélectionnée comme point de départ jusqu'à ce que vous arrêtiez la comparaison.

Utilisez les flèches pour développer ou réduire les modifications. Un point de bifurcation reste visible même lorsque son groupe est réduit. Le graphe affiche les modifications héritées une seule fois, sur la branche où elles ont été effectuées.

- **Aperçu** ouvre une copie en lecture seule dans une fenêtre d'ordinateur distincte.
- **Passer à cette version** ouvre une copie modifiable de n'importe quelle révision. La première modification que vous enregistrez crée une branche à partir de cette révision. Fermer sans modifier ne crée aucune nouvelle branche.
- Sélectionnez une révision pour ouvrir sa branche, la renommer ou choisir **Définir par défaut**. La modification de la branche par défaut s'applique aux ouvertures ultérieures. Les monteurs déjà en train de travailler sur une branche y restent.
- **Créer un point de contrôle…** attribue un titre et une description facultative à une révision. Un point de contrôle regroupe toutes les modifications depuis le point de contrôle précédent, y compris le travail des collaborateurs. Les modifications ultérieures forment un groupe à l'extrémité de la branche. Développez n'importe quel groupe pour comparer, extraire ou créer un point de contrôle sur une modification individuelle. L'état de développement est propre à votre affichage.
- Un point de contrôle apparaît sur chaque branche qui inclut sa révision. Par exemple, ajouter un point de contrôle à la révision 20 entre les points de contrôle aux révisions 10 et 30 scinde le groupe en 11–20 et 21–30 sur un historique linéaire. Le supprimer réunit de nouveau les groupes. Chaque révision reste accessible.

Les collaborateurs sur une même branche conservent des têtes de lecture et des sélections indépendantes. Shrimply applique automatiquement les modifications compatibles à la dernière révision. En cas de conflit entre modifications simultanées, **Enregistrer comme nouvelle branche** préserve votre brouillon sur une branche distincte et l'ouvre. **Recharger la branche** demande confirmation avant de remplacer votre brouillon par la version partagée. Le montage actif nécessite une connexion au serveur. Chaque révision a au plus un parent. Il n'existe pas de fusion inter-branches.

- **Enregistrer sous…** enregistre la révision partagée actuelle en tant que nouveau projet local `.shrimplydb` ou instantané `.shrimp`. L'historique du serveur reste sur le serveur. Conservez le dossier `.media` adjacent avec le fichier enregistré.
- Les scènes [Blender](../editor/integrations/blender.md) et [Manim](../editor/integrations/manim.md) sont prises en charge uniquement dans les projets locaux sur ordinateur : elles exécutent des outils locaux externes et s'appuient sur des importations locales ou des ressources externes non incluses sur le serveur. Effectuez leur rendu en fichiers média avant de les ajouter à un projet partagé.
- **Paramètres → Cache → Effacer** supprime les médias téléchargés localement et les ressources Ebi distantes épinglées sans affecter le stockage du serveur.

### Historique des versions en CLI

Mettez à niveau Shrimply et le serveur de projets ensemble. Adressez un projet partagé dans la CLI avec `SERVER_URL#PROJECT_UUID` pour suivre sa branche par défaut actuelle.

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history branches
shrimply --project "$shared_project" project history list --grouped
shrimply --project "$shared_project" project history checkout --revision 8
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history checkpoint --revision 12 --name 'Review cut' --description 'Trimmed the opening scene'
shrimply --project "$shared_project" --dry-run project history remove-checkpoint --revision 12
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

Utilisez la cible `target` renvoyée par `checkout` ou `branches` comme prochain argument `--project` pour rester sur cette branche. Une extraction crée une nouvelle cible à chaque fois. Réutilisez la même cible pour continuer à la modifier. Utilisez `project history rename-branch --branch UUID --name NAME` et `project history make-default --branch UUID` avec l'ID de branche issu de `branches`. Omettez `--grouped` pour lister chaque modification.

Omettez `--dry-run` sur `restore` pour publier la révision restaurée comme nouvelle tête (`--expected-head` abandonne si de nouvelles modifications ont été publiées entre-temps).

### Fichiers texte intégrés au projet

Les projets peuvent intégrer des scripts et des données texte sous des chemins
sensibles à la casse :

```sh
shrimply --project "$shared_project" project files write --path scenes/title.ebi --text 'wait(2s)'
shrimply --project "$shared_project" ebi check-file --path scenes/title.ebi
shrimply --project "$shared_project" ebi insert --path scenes/title.ebi --frame 0
shrimply --project "$shared_project" project files read --path scenes/title.ebi
```

Les scripts Ebi intégrés résolvent les imports relatifs dans l’arborescence de
fichiers du projet, et les ressources HTTP distantes récupérées par un script
Ebi partagé sont épinglées sur le serveur pour tous les collaborateurs.

## Stockage, configuration et mises à niveau

Le conteneur stocke `/data/projects.sqlite` aux côtés de `/data/projects.sqlite.blobs/`. Pour monter en bind-mount des répertoires hôtes au lieu d'un volume nommé, rendez-les accessibles en écriture par l'UID/GID `10001` (par exemple, `sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`) et montez-les sur `/data`. Arrêtez le serveur avant de sauvegarder ou de déplacer les deux chemins ensemble.

Mettez à niveau l'éditeur et le serveur ensemble pour le protocole de projet 7. Sauvegardez les deux chemins avant le premier démarrage. La mise à niveau place les révisions existantes sur **Main**, préserve leurs identifiants et transforme les noms de versions existants en points de contrôle. Pour revenir en arrière, restaurez ensemble la base de données et les blobs d'avant la mise à niveau.

### Variables d’environnement et CLI

```text
shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH
```

`LISTEN_ADDRESS` vaut `0.0.0.0:27486` par défaut ; `DATABASE_PATH` vaut
`/data/projects.sqlite` par défaut dans Docker (`--version` et `--build-info`
affichent les métadonnées de version et quittent).

| Variable | Obligatoire | Défaut | Description |
| --- | --- | --- | --- |
| `SHRIMPLY_PROJECT_SERVER_USERNAME` | Oui | Aucun | Nom d’utilisateur de connexion (non vide, sans `:`). |
| `SHRIMPLY_PROJECT_SERVER_PASSWORD` | Oui | Aucun | Mot de passe de connexion (non vide). |
| `SHRIMPLY_PROJECT_SERVER_NAME` | Non | Nom d’hôte | Nom affiché dans le catalogue et la découverte LAN (80 caractères max). |
| `SHRIMPLY_PROJECT_SERVER_DISCOVERY` | Non | Activé (hors loopback) | Définir sur `0` pour désactiver le DNS-SD LAN (`_shrimply._tcp.local.`). |
| `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET` | Non | Désactivé | Chemin du socket Unix de `packaging/project-server-maintenance.py` pour redémarrage/mise à niveau à distance. |
| `SHRIMPLY_BUILD_GIT_HASH` | Non | Aucun | SHA de commit sur 40 caractères requis pour la vérification de la maintenance à distance. |

### Redémarrage et mise à niveau à distance

Sur un hôte Linux Docker Compose, exécutez le gestionnaire de maintenance à côté
de Compose :

```console
$ mkdir -p ./project-server-maintenance
$ python3 packaging/project-server-maintenance.py --compose-file ./compose.yaml \
    --socket ./project-server-maintenance/manager.sock --pull
```

Montez `./project-server-maintenance:/maintenance` dans le conteneur (montez le
répertoire, pas le fichier socket lui-même), définissez
`SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock` et
transférez `/shrimply.project.maintenance.v1.ProjectMaintenance/*` si vous
utilisez un proxy inverse.

| Option | Défaut | Description |
| --- | --- | --- |
| `--compose-file` | Obligatoire | Chemin vers `compose.yaml`. |
| `--socket` | Obligatoire | Chemin hôte du socket Unix. |
| `--service` | `shrimply-project-server` | Nom du service Compose. |
| `--server-uid` | `10001` | UID hôte autorisé à se connecter au socket. |
| `--pull` | Désactivé | Interroge le registre toutes les 5 min pour les mises à niveau (sinon vérifie l’image locale toutes les 15 s pour les redémarrages). |
