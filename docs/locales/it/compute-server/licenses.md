# Licenze del server di calcolo

Il server di calcolo stesso è rilasciato sotto la licenza GNU Affero General
Public License, versione 3 o successiva. Consulta
[compute-server/LICENSE](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE).

L'accelerazione GPU si basa su
[CUDA Toolkit e driver video](https://docs.nvidia.com/cuda/eula/) di NVIDIA. Il
server scarica inoltre su richiesta pesi di modelli di terze parti. Tali pesi
mantengono i rispettivi termini di licenza e non sono coperti dalla licenza
AGPL del server.

## Licenze dei modelli con restrizioni

<a id="minimax-h3-license"></a>

### MiniMax H3

I pesi per la generazione video di MiniMax H3 sono regolati dal **MiniMax H3
Community License Agreement**. L'utilizzo è limitato al suo Applicable
Territory, che esclude l'Unione Europea, il Regno Unito, la Corea del Sud e gli
Stati Uniti, con ulteriori restrizioni su utilizzo, distribuzione e uso
commerciale. Leggi la
[licenza upstream di MiniMax H3](https://huggingface.co/MiniMaxAI/MiniMax-H3/blob/main/LICENSE)
prima di scaricare il modello.

<a id="indextts-license"></a>

### IndexTTS

IndexTTS 2 e 2.5 sono regolati dal **bilibili Model Use License Agreement**.
Leggi l'accordo prima di scaricare i modelli:

- [Licenza upstream di IndexTTS](https://github.com/index-tts/index-tts/blob/main/LICENSE)
- [Copia inclusa in Shrimply](https://github.com/soirihiroka/shrimply/blob/main/compute-server/src/api/tts/index_tts_2_0/LICENSE)

### VGGT-1B (VGGT-SLAM)

I pesi dei modelli VGGT_SPARK e VGGT-1B sono rilasciati sotto la licenza
**Creative Commons Attribution-NonCommercial 4.0 International (CC BY-NC 4.0)**.

## Altri modelli inclusi e avvisi

Ulteriori pesi di modelli e dipendenze — tra cui SAM 2.1 (Apache 2.0),
PP-OCRv6 Small (Apache 2.0), COLMAP (BSD 3-Clause), VGGT-SLAM (BSD 2-Clause),
SALAD (GPLv3) e Wan ([Wan 2.1 1.3B](https://huggingface.co/Wan-AI/Wan2.1-T2V-1.3B-Diffusers),
[Wan 2.2 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B-Diffusers)) — sono
elencati in
[compute-server/THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/compute-server/THIRDPARTY.md).
