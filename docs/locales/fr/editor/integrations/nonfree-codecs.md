# Codecs non libres

Les versions Linux, macOS et Windows peuvent ouvrir des clips locaux RED R3D (`.r3d`) et Blackmagic RAW (`.braw`) via un processus worker de codec isolé et un adaptateur fournisseur correspondant. L’éditeur conserve son pipeline FFmpeg standard et se compile sans les SDK des fournisseurs.

## RED R3D et Blackmagic RAW

| Format | Disponibilité | Configuration |
| --- | --- | --- |
| RED R3D (`.r3d`) | Flatpak Linux x86-64, application macOS Apple Silicon, ZIP Windows x86-64 | Fourni avec le binaire worker. Ouvrez **Paramètres → Intégrations → Codecs non libres** pour consulter le contrat de licence utilisateur final et télécharger l’adaptateur ainsi que les bibliothèques d’exécution, puis activez ou désactivez le décodage pour les nouveaux clips. |
| Blackmagic RAW (`.braw`) et compilations personnalisées | Compilation depuis les sources | Compilez le worker et les adaptateurs fournisseurs avec les SDK des fournisseurs, puis faites pointer `SHRIMPLY_BRAW_WORKER` ou `SHRIMPLY_RED_WORKER` vers l’exécutable worker. Consultez [vendor/nonfree-codec/README.md](https://github.com/soirihiroka/shrimply/tree/main/vendor/nonfree-codec) pour les options de compilation, les versions de SDK et les détails d’empaquetage. |

## Transport des images

Chaque clip RAW ouvert s’exécute dans son propre processus worker. Les images CPU RGB48 décodées sont transférées via la mémoire partagée à l’aide d’échantillons iceoryx2 prêtés, sans copies supplémentaires. Sous Linux, avec l’adaptateur CUDA optionnel et un moteur de rendu NVIDIA compatible, les clips RED peuvent effectuer la décompression et le dématriçage directement sur le GPU via CUDA IPC, puis être transférés vers Vulkan.

Pour les conditions de licence des SDK et moteurs d’exécution des fournisseurs, consultez les [Licences](../../licenses.md#nonfree-sdk-and-codec-terms).
