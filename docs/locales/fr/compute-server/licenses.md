# Licences du serveur de calcul

Le serveur de calcul lui-même est distribué sous la licence GNU Affero General Public
License, version 3 ou ultérieure. Voir
[compute-server/LICENSE](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE).

L’accélération GPU s’appuie sur le
[CUDA Toolkit et le pilote d’affichage](https://docs.nvidia.com/cuda/eula/) de NVIDIA. Le
serveur télécharge également à la demande des poids de modèles tiers. Ces poids conservent
leurs propres conditions de licence et ne sont pas couverts par la licence AGPL du serveur.

## Licences de modèles restreintes

<a id="minimax-h3-license"></a>

### MiniMax H3

Les poids de génération vidéo MiniMax H3 sont régis par le **MiniMax H3 Community
License Agreement**. Leur utilisation est restreinte au territoire applicable (Applicable Territory), qui
exclut l’Union européenne, le Royaume-Uni, la Corée du Sud et les États-Unis,
avec des restrictions supplémentaires sur l’utilisation, la distribution et l’usage commercial.
Lisez la [licence MiniMax H3 en amont](https://huggingface.co/MiniMaxAI/MiniMax-H3/blob/main/LICENSE)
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

## Autres modèles inclus et mentions légales

Les poids de modèles et dépendances supplémentaires — notamment SAM 2.1 (Apache 2.0),
PP-OCRv6 Small (Apache 2.0), COLMAP (BSD 3-Clause), VGGT-SLAM (BSD 2-Clause),
SALAD (GPLv3) et Wan ([Wan 2.1 1.3B](https://huggingface.co/Wan-AI/Wan2.1-T2V-1.3B-Diffusers),
[Wan 2.2 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B-Diffusers)) — sont
répertoriés dans
[compute-server/THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/compute-server/THIRDPARTY.md).
