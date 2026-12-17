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

Les collaborateurs conservent des têtes de lecture et des sélections
indépendantes. Les modifications sans chevauchement fusionnent automatiquement
sur la dernière révision ; l’édition active requiert une connexion au serveur.

- Utilisez **Enregistrer sous** pour exporter un fichier `.shrimp` autonome
  avec son dossier `.media` adjacent (déplacez les deux ensemble).
- Rendez les scènes [Blender](../editor/integrations/blender.md) et
  [Manim](../editor/integrations/manim.md) en fichiers médias avant de les
  ajouter à un projet partagé.
- **Paramètres → Cache → Vider** supprime les médias téléchargés localement et
  les ressources Ebi distantes épinglées sans affecter le stockage du serveur.

### Historique des versions en CLI

Mettez à jour Shrimply et le serveur de projets ensemble. Adressez un projet
partagé dans la CLI avec `SERVER_URL#PROJECT_UUID` :

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history list
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history name --revision 12 --name 'Review cut'
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

Omettez `--dry-run` pour publier la révision restaurée comme nouvelle tête
(`--expected-head` annule l’opération si des modifications plus récentes sont
arrivées entre-temps).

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

Le conteneur stocke `/data/projects.sqlite` à côté de
`/data/projects.sqlite.blobs/`. Pour monter en bind des répertoires de l’hôte au
lieu d’un volume nommé, rendez-les accessibles en écriture à l’UID/GID `10001`
(par exemple `sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`) et
montez-les sur `/data`. Arrêtez le serveur avant de sauvegarder ou déplacer les
deux chemins ensemble.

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
