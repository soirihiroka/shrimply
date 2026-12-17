# Codecs non libres

Les versions de bureau sous Linux, macOS et Windows peuvent décoder des rushs locaux RED R3D (`.r3d`) et Blackmagic RAW (`.braw`) via un processus worker isolé sans intégrer les SDK propriétaires des fournisseurs dans le binaire principal de l’éditeur.

## Configuration par format

| Format | Disponibilité | Configuration |
| --- | --- | --- |
| RED R3D (`.r3d`) | Flatpak Linux x86-64, application macOS Apple Silicon, version Windows x86-64 | Ouvrez **Paramètres → Intégrations → Codecs non libres**, consultez le contrat de licence du fournisseur, téléchargez l’adaptateur ainsi que les bibliothèques d’exécution, puis activez le décodage pour les nouveaux plans. |
| Blackmagic RAW (`.braw`) et compilations personnalisées | Compilation depuis les sources | Compilez le worker et les adaptateurs fournisseurs avec les SDK des fournisseurs, puis faites pointer `SHRIMPLY_BRAW_WORKER` ou `SHRIMPLY_RED_WORKER` vers l’exécutable worker. Consultez [vendor/nonfree-codec/README.md](https://github.com/soirihiroka/shrimply/tree/main/vendor/nonfree-codec) pour les versions de SDK et les options de compilation. |

Pour les conditions de licence des SDK et moteurs d’exécution des fournisseurs, consultez les [Licences](../../licenses.md#nonfree-sdk-and-codec-terms).
