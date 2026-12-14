# Fonctionnement

`shrimply-project-server` héberge les projets Shrimply partagés, l’historique des révisions, les médias adressés par contenu et les sessions de capture en direct via gRPC sur HTTP/2 (protocole 6, port par défaut `27486`).

- **`GET /v1`** indique la version du protocole, la version de compilation, la révision Git et le nom du serveur pour vérifier la compatibilité avant la connexion.
- **Découverte réseau local** annonce `_shrimply._tcp.local.` via DNS-SD sur les adresses autres que l’interface de bouclage, sauf si `SHRIMPLY_PROJECT_SERVER_DISCOVERY=0`.
- **Stockage** conserve les métadonnées, les révisions et les fichiers texte intégrés dans une base de données SQLite, ainsi que les médias binaires dédupliqués dans `<database>.blobs/<sha256>` (téléversements par morceaux reprenables, lectures par plages d’octets, pics de forme d’onde partagés). **Vider le cache** supprime les médias téléchargés localement et les ressources Ebi.

## Projets partagés

Sélectionnez votre [serveur de projets](install.md) sous **Emplacement** lors de la création d’un projet, ou ouvrez un projet partagé existant depuis le lanceur. Les collaborateurs conservent des têtes de lecture et des sélections indépendantes ; les modifications qui ne se chevauchent pas sont fusionnées sur la dernière révision, tandis que les modifications actives nécessitent une connexion au serveur.

Utilisez **Enregistrer sous** pour exporter un fichier `.shrimp` local et son dossier `.media` adjacent (déplacez les deux ensemble). Effectuez le rendu des sources Blender et Manim en médias avant de les importer dans un projet partagé. Le serveur relaie également à la demande les flux de capture en direct partagés et les enregistrements distants entre les hôtes connectés.

## Historique des versions

Chaque modification publiée crée une révision. Mettez à niveau Shrimply et le serveur de projets ensemble. Désignez un projet partagé dans la CLI avec `SERVER_URL#PROJECT_UUID` :

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history list
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history name --revision 12 --name 'Review cut'
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

Omettez `--dry-run` pour publier la révision restaurée comme nouvelle tête (`--expected-head` rejette la restauration si des modifications plus récentes ont été reçues).

## Fichiers texte du projet

Les projets peuvent intégrer des scripts et des données texte sous des chemins sensibles à la casse (jusqu’à 512 fichiers, 256 Kio chacun, 2 Mio au total). Des vérifications par empreinte empêchent les écritures obsolètes d’écraser des modifications concurrentes :

```sh
shrimply --project "$shared_project" project files write --path scenes/title.ebi --text 'wait(2s)'
shrimply --project "$shared_project" ebi check-file --path scenes/title.ebi
shrimply --project "$shared_project" ebi insert --path scenes/title.ebi --frame 0
shrimply --project "$shared_project" project files read --path scenes/title.ebi
```

Les scripts Ebi intégrés résolvent les importations relatives dans l’arborescence de fichiers du projet ; les ressources HTTP distantes récupérées par un script Ebi partagé sont épinglées sur le serveur pour tous les collaborateurs.
