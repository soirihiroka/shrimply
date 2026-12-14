# Licenze

Shrimply è software libero concesso in licenza ai sensi della GNU General Public License,
versione 3 o successiva. Il server di calcolo è concesso in licenza separatamente ai sensi della GNU
Affero General Public License, versione 3 o successiva.

Alcune funzionalità opzionali e alcuni backend GPU dipendono da SDK, runtime o
pesi di modelli dei rispettivi fornitori con termini di licenza separati. Tali termini si applicano ai componenti di terze parti
e non sono sostituiti dalla licenza GPL o AGPL di Shrimply.

## Termini per SDK e codec non liberi

| Componente | Termini |
| --- | --- |
| Interfacce GPU NVIDIA | Le funzionalità accelerate da GPU utilizzano [CUDA Toolkit e driver video](https://docs.nvidia.com/cuda/eula/), [OptiX SDK](https://developer.nvidia.com/designworks/optix/download), [Optical Flow SDK](https://developer.nvidia.com/optical-flow-sdk) e [Video Codec SDK](https://developer.nvidia.com/video-codec-sdk) di NVIDIA. Esamina i termini di NVIDIA prima di compilare o utilizzare tali funzionalità. |
| RED R3D e Blackmagic RAW | Il worker dei codec e il crate IPC sono concessi in licenza MIT. Ciascun SDK del fornitore e runtime ridistribuibile mantiene i propri termini: [RED R3D SDK License Agreement](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement) e [Blackmagic RAW SDK Agreement](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2). Consulta [Codec non liberi](editor/integrations/nonfree-codecs.md) per la configurazione. |
| FDK AAC | Le build opzionali con FDK AAC comportano avvisi separati, requisiti di disponibilità del codice sorgente e brevetti ai sensi della [licenza FDK AAC](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE). Le esportazioni standard di Shrimply collegano invece la libreria libera Shrimply AAC. |

## Licenze di altri componenti

- **Server di calcolo:** [Licenze del server di calcolo](compute-server/licenses.md)
  copre AGPLv3, MiniMax H3, IndexTTS, VGGT-1B e altri pesi di modelli
  scaricati.
- **Ebi:** [Risorse grafiche e font inclusi](ebi/development.md#bundled-artwork-and-fonts)
  copre Microsoft Fluent UI System Icons, Google Material Symbols, RaTeX e i
  font matematici KaTeX.

Consulta la
[licenza principale](https://github.com/soirihiroka/shrimply/blob/main/LICENSE),
la [licenza del server di calcolo](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE)
e le [note di terze parti](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
del repository per i termini completi.
