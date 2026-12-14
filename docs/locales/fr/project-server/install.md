# Installation du serveur de projets

## Exécution avec Docker

Créez `project-server.env` avec les identifiants (ce compte accède à tous les projets du serveur) :

```dotenv
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

Enregistrez `compose.yaml` à côté de `project-server.env` et démarrez-le avec `docker compose up -d` :

```docker-compose
services:
  shrimply-project-server:
    image: ghcr.io/soirihiroka/shrimply-project:dev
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

Cela lie le serveur à `127.0.0.1:27486` pour une utilisation locale ou derrière un proxy inverse. Pour un accès direct sur le réseau local avec découverte DNS-SD, remplacez `ports` par `network_mode: host` et définissez `SHRIMPLY_PROJECT_SERVER_NAME` afin que Docker ne signale pas l’identifiant du conteneur.

## Stockage

Le serveur stocke `/data/projects.sqlite` (métadonnées et texte intégré) à côté de `/data/projects.sqlite.blobs/` (médias adressés par contenu, dont le nom est obtenu en ajoutant `.blobs` au chemin de la base de données).

Pour monter des répertoires de l’hôte par liaison (`bind mount`) au lieu d’un volume nommé, rendez-les accessibles en écriture à l’UID/GID `10001` du conteneur (par exemple `sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`) et montez-les sur `/data` (et éventuellement un second disque sur `/data/projects.sqlite.blobs`). Arrêtez le serveur avant de sauvegarder ou de déplacer les deux chemins ensemble.

## Configuration

### Variables d’environnement

| Variable | Obligatoire | Par défaut | Description |
| --- | --- | --- | --- |
| `SHRIMPLY_PROJECT_SERVER_USERNAME` | Oui | — | Nom d’utilisateur de connexion (non vide, sans `:`). |
| `SHRIMPLY_PROJECT_SERVER_PASSWORD` | Oui | — | Mot de passe de connexion (non vide). |
| `SHRIMPLY_PROJECT_SERVER_NAME` | Non | Nom d’hôte | Nom affiché pour `GET /v1`, le catalogue et la découverte réseau local (80 caractères max). |
| `SHRIMPLY_PROJECT_SERVER_DISCOVERY` | Non | Activée (hors bouclage) | Définir sur `0` pour désactiver la découverte DNS-SD sur le réseau local (`_shrimply._tcp.local.`). |
| `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET` | Non | Désactivé | Chemin du socket Unix issu de `packaging/project-server-maintenance.py` pour le redémarrage et la mise à niveau à distance. |
| `SHRIMPLY_BUILD_GIT_HASH` | Non | — | Empreinte SHA de commit de 40 caractères renvoyée par `GET /v1` et `--build-info` (requise pour la maintenance à distance). |

### Arguments de la CLI

```text
shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH
```

- `LISTEN_ADDRESS` vaut `0.0.0.0:27486` par défaut.
- `DATABASE_PATH` vaut `/data/projects.sqlite` par défaut dans Docker.
- `--version` et `--build-info` affichent les métadonnées de version et de protocole puis quittent.

## Connexion depuis Shrimply

1. Ajoutez l’URL du serveur (par exemple `http://127.0.0.1:27486`) dans **Paramètres → Serveurs → Serveurs de projets** et connectez-vous (ou utilisez `shrimply project login`). Les noms d’hôte nus essaient d’abord HTTPS, puis HTTP sur le port `27486`.
2. [Créez ou ouvrez un projet partagé](index.md#shared-projects) depuis le lanceur.

Derrière un proxy inverse, terminez le chiffrement HTTPS et transmettez `GET /v1`, `/shrimply.project.v4.ProjectSignIn/*` et `/shrimply.project.v4.ProjectService/*` en HTTP/2 en clair (en supprimant tout préfixe de chemin d’URL).

## Redémarrage et mise à niveau à distance

Sur un hôte Linux Docker Compose, exécutez le gestionnaire de maintenance :

```console
$ mkdir -p ./project-server-maintenance
$ python3 packaging/project-server-maintenance.py --compose-file ./compose.yaml \
    --socket ./project-server-maintenance/manager.sock --pull
```

Montez par liaison `./project-server-maintenance:/maintenance` dans le conteneur (et non le fichier socket lui-même), définissez `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock` et transmettez `/shrimply.project.maintenance.v1.ProjectMaintenance/*` si vous utilisez un proxy inverse.

| Option | Par défaut | Description |
| --- | --- | --- |
| `--compose-file` | Obligatoire | Chemin vers `compose.yaml`. |
| `--socket` | Obligatoire | Chemin sur l’hôte pour le socket Unix. |
| `--service` | `shrimply-project-server` | Nom du service Compose. |
| `--server-uid` | `10001` | UID de l’hôte autorisé à se connecter au socket. |
| `--pull` | Désactivé | Interroge le registre toutes les 5 min pour les mises à niveau (sinon vérifie l’image locale toutes les 15 s pour les redémarrages). |
