# Licences

Shrimply est un logiciel libre publié sous la licence GNU General Public License,
version 3 ou ultérieure. Le serveur de calcul est publié séparément sous la
licence GNU Affero General Public License, version 3 ou ultérieure.

Certaines fonctionnalités facultatives et certains moteurs GPU dépendent de SDK
fournisseurs, d’environnements d’exécution ou de poids de modèles soumis à des
conditions de licence distinctes. Ces conditions s’appliquent aux composants
tiers et ne sont pas remplacées par la licence GPL ou AGPL de Shrimply.

## Conditions des SDK et codecs non libres

| Composant | Conditions |
| --- | --- |
| Interfaces GPU NVIDIA | Les fonctionnalités accélérées par GPU utilisent [CUDA Toolkit and display driver](https://docs.nvidia.com/cuda/eula/), [OptiX SDK](https://developer.nvidia.com/designworks/optix/download), [Optical Flow SDK](https://developer.nvidia.com/optical-flow-sdk) et [Video Codec SDK](https://developer.nvidia.com/video-codec-sdk) de NVIDIA. Consultez les conditions de NVIDIA avant de compiler ou d’utiliser ces fonctionnalités. |
| RED R3D et Blackmagic RAW | Le processus de travail des codecs et la crate IPC sont sous licence MIT. Chaque SDK fournisseur et environnement d’exécution redistribuable conserve ses propres conditions : [RED R3D SDK License Agreement](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement) et [Blackmagic RAW SDK Agreement](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2). Voir [Codecs non libres](editor/integrations/nonfree-codecs.md) pour la configuration. |
| FDK AAC | Les compilations FDK AAC facultatives comportent des exigences distinctes en matière de mentions, de disponibilité du code source et de brevets en vertu de la [licence FDK AAC](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE). Les exports Shrimply standard utilisent à la place la bibliothèque libre Shrimply AAC. |

## Licences des autres composants

- **Serveur de calcul :** [Licences du serveur de calcul](compute-server/licenses.md)
  couvre AGPLv3, MiniMax H3, IndexTTS, VGGT-1B ainsi que d’autres poids de
  modèles téléchargés.
- **Ebi :** [Ressources graphiques et polices incluses](ebi/development.md#bundled-artwork-and-fonts)
  couvre Microsoft Fluent UI System Icons, Google Material Symbols, RaTeX et les
  polices mathématiques KaTeX.

Consultez la
[licence principale](https://github.com/soirihiroka/shrimply/blob/main/LICENSE),
la [licence du serveur de calcul](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE)
et les [mentions tierces](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
du dépôt pour connaître les conditions complètes.
