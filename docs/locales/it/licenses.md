# Licenze

Shrimply è software libero concesso in licenza ai sensi della GNU General Public
License, versione 3 o successiva. Il [server di calcolo](servers/compute-server.md)
è concesso in licenza separatamente ai sensi della GNU Affero General Public
License, versione 3 o successiva.

I backend GPU opzionali, i codec e i pesi dei modelli scaricati hanno i propri
termini di licenza, che si applicano a tali componenti di terze parti e non sono
sostituiti dalla licenza GPL o AGPL di Shrimply.

## Termini per SDK e codec non liberi

| Componente | Termini |
| --- | --- |
| Interfacce GPU NVIDIA | Le funzionalità accelerate da GPU utilizzano [CUDA Toolkit e driver video](https://docs.nvidia.com/cuda/eula/), [OptiX SDK](https://developer.nvidia.com/designworks/optix/download), [Optical Flow SDK](https://developer.nvidia.com/optical-flow-sdk) e [Video Codec SDK](https://developer.nvidia.com/video-codec-sdk) di NVIDIA. Esamina i termini di NVIDIA prima di compilare o utilizzare tali funzionalità. |
| RED R3D e Blackmagic RAW | Il worker dei codec e il crate IPC sono concessi in licenza MIT. Ciascun SDK del fornitore e runtime ridistribuibile mantiene i propri termini: [RED R3D SDK License Agreement](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement) e [Blackmagic RAW SDK Agreement](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2). Consulta [Codec non liberi](editor/integrations/nonfree-codecs.md) per la configurazione. |
| FDK AAC | Le build opzionali con FDK AAC comportano avvisi separati, requisiti di disponibilità del codice sorgente e brevetti ai sensi della [licenza FDK AAC](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE). Le esportazioni standard di Shrimply collegano invece la libreria libera Shrimply AAC. |

## Server di calcolo e pesi dei modelli

Il server di calcolo stesso è rilasciato sotto la licenza GNU Affero General
Public License, versione 3 o successiva
([compute-server/LICENSE](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE)).
I pesi dei modelli di terze parti scaricati mantengono i rispettivi accordi di
licenza:

<a id="minimax-h3-license"></a>

### MiniMax H3

I pesi per la generazione video di MiniMax H3 sono regolati dal **MiniMax H3
Community License Agreement**. L'utilizzo è limitato al suo Applicable Territory
(che esclude l'Unione Europea, il Regno Unito, la Corea del Sud e gli Stati
Uniti), con ulteriori restrizioni su utilizzo, distribuzione e uso commerciale.
Leggi la [licenza upstream di MiniMax H3](https://huggingface.co/MiniMaxAI/MiniMax-H3/blob/main/LICENSE)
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

### Altri modelli e avvisi

Ulteriori pesi di modelli e dipendenze — tra cui SAM 2.1 (Apache 2.0),
PP-OCRv6 Small (Apache 2.0), COLMAP (BSD 3-Clause), VGGT-SLAM (BSD 2-Clause),
SALAD (GPLv3) e Wan ([Wan 2.1 1.3B](https://huggingface.co/Wan-AI/Wan2.1-T2V-1.3B-Diffusers),
[Wan 2.2 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B-Diffusers)) — sono
elencati in
[compute-server/THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/compute-server/THIRDPARTY.md).

## Risorse grafiche e font inclusi in Ebi

Ebi include cataloghi di icone e font matematici di terze parti sotto licenze
open source; consulta
[Sviluppo di Ebi](ebi/development.md#bundled-artwork-and-fonts) per i link agli
avvisi di Microsoft Fluent UI System Icons, Google Material Symbols, RaTeX e dei
font KaTeX, e consulta la
[licenza principale](https://github.com/soirihiroka/shrimply/blob/main/LICENSE)
e le [note di terze parti](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
del repository per i termini completi.
