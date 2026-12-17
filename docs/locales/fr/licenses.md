# Licences

Shrimply est un logiciel libre publié sous la licence GNU General Public License,
version 3 ou ultérieure. Le [serveur de calcul](servers/compute-server.md) est
publié séparément sous la licence GNU Affero General Public License, version 3 ou
ultérieure.

Les moteurs GPU facultatifs, les codecs et les poids de modèles téléchargés sont
soumis à leurs propres conditions de licence, qui s’appliquent à ces composants
tiers et ne sont pas remplacées par la licence GPL ou AGPL de Shrimply.

## Conditions des SDK et codecs non libres

| Composant | Conditions |
| --- | --- |
| Interfaces GPU NVIDIA | Les fonctionnalités accélérées par GPU utilisent [CUDA Toolkit and display driver](https://docs.nvidia.com/cuda/eula/), [OptiX SDK](https://developer.nvidia.com/designworks/optix/download), [Optical Flow SDK](https://developer.nvidia.com/optical-flow-sdk) et [Video Codec SDK](https://developer.nvidia.com/video-codec-sdk) de NVIDIA. Consultez les conditions de NVIDIA avant de compiler ou d’utiliser ces fonctionnalités. |
| RED R3D et Blackmagic RAW | Le processus de travail des codecs et la crate IPC sont sous licence MIT. Chaque SDK fournisseur et environnement d’exécution redistribuable conserve ses propres conditions : [RED R3D SDK License Agreement](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement) et [Blackmagic RAW SDK Agreement](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2). Voir [Codecs non libres](editor/integrations/nonfree-codecs.md) pour la configuration. |
| FDK AAC | Les compilations FDK AAC facultatives comportent des exigences distinctes en matière de mentions, de disponibilité du code source et de brevets en vertu de la [licence FDK AAC](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE). Les exports Shrimply standard utilisent à la place la bibliothèque libre Shrimply AAC. |

## Serveur de calcul et poids de modèles

Le serveur de calcul lui-même est distribué sous la licence GNU Affero General
Public License, version 3 ou ultérieure
([compute-server/LICENSE](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE)).
Les poids de modèles tiers téléchargés conservent leurs propres accords de
licence :

<a id="minimax-h3-license"></a>

### MiniMax H3

Les poids de génération vidéo MiniMax H3 sont régis par le **MiniMax H3 Community
License Agreement**. Leur utilisation est restreinte à son Territoire applicable
(qui exclut l’Union européenne, le Royaume-Uni, la Corée du Sud et les
États-Unis), avec des restrictions supplémentaires sur l’utilisation, la
distribution et l’usage commercial. Lisez la [licence MiniMax H3 en amont](https://huggingface.co/MiniMaxAI/MiniMax-H3/blob/main/LICENSE)
avant de télécharger le modèle.

<a id="indextts-license"></a>

### IndexTTS

IndexTTS 2 et 2.5 sont régis par le **bilibili Model Use License Agreement**.
Lisez l’accord avant de télécharger les modèles :

- [Licence IndexTTS en amont](https://github.com/index-tts/index-tts/blob/main/LICENSE)
- [Copie incluse dans Shrimply](https://github.com/soirihiroka/shrimply/blob/main/compute-server/src/api/tts/index_tts_2_0/LICENSE)

### VGGT-1B (VGGT-SLAM)

Les poids des modèles VGGT_SPARK et VGGT-1B sont sous licence **Creative Commons
Attribution-NonCommercial 4.0 International (CC BY-NC 4.0)**.

### Autres modèles et mentions

Les poids de modèles et dépendances supplémentaires — notamment SAM 2.1 (Apache 2.0),
PP-OCRv6 Small (Apache 2.0), COLMAP (BSD 3-Clause), VGGT-SLAM (BSD 2-Clause),
SALAD (GPLv3) et Wan ([Wan 2.1 1.3B](https://huggingface.co/Wan-AI/Wan2.1-T2V-1.3B-Diffusers),
[Wan 2.2 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B-Diffusers)) — sont
répertoriés dans
[compute-server/THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/compute-server/THIRDPARTY.md).

## Ressources graphiques et polices incluses dans Ebi

Ebi inclut des catalogues d’icônes et des polices mathématiques tiers sous
licences open source ; consultez
[Développement d’Ebi](ebi/development.md#bundled-artwork-and-fonts) pour les
liens vers les mentions des polices et icônes Microsoft Fluent UI System Icons,
Google Material Symbols, RaTeX et KaTeX, ainsi que la
[licence principale](https://github.com/soirihiroka/shrimply/blob/main/LICENSE)
et les [mentions tierces](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
du dépôt pour les conditions complètes.
