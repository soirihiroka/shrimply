# Licenças

O Shrimply é um software livre licenciado sob a GNU General Public License,
versão 3 ou posterior. O servidor de computação é licenciado separadamente sob a
GNU Affero General Public License, versão 3 ou posterior.

Alguns recursos opcionais e backends de GPU dependem de SDKs, runtimes ou pesos
de modelos de fornecedores com termos de licença separados. Esses termos se
aplicam aos componentes de terceiros e não são substituídos pela licença GPL ou
AGPL do Shrimply.

## Termos de SDKs e codecs não livres

| Componente | Termos |
| --- | --- |
| Interfaces de GPU NVIDIA | Os recursos acelerados por GPU usam o [CUDA Toolkit e o driver de vídeo](https://docs.nvidia.com/cuda/eula/), o [OptiX SDK](https://developer.nvidia.com/designworks/optix/download), o [Optical Flow SDK](https://developer.nvidia.com/optical-flow-sdk) e o [Video Codec SDK](https://developer.nvidia.com/video-codec-sdk) da NVIDIA. Analise os termos da NVIDIA antes de compilar ou usar esses recursos. |
| RED R3D e Blackmagic RAW | O worker de codecs e a crate de IPC são licenciados sob a licença MIT. Cada SDK de fornecedor e runtime redistribuível mantém seus próprios termos: [RED R3D SDK License Agreement](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement) e [Blackmagic RAW SDK Agreement](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2). Consulte [Codecs não livres](editor/integrations/nonfree-codecs.md) para ver a configuração. |
| FDK AAC | Compilações opcionais com FDK AAC trazem requisitos separados de aviso, disponibilidade de código-fonte e patentes sob a [licença do FDK AAC](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE). As exportações padrão do Shrimply vinculam, em vez disso, a biblioteca livre Shrimply AAC. |

## Outras licenças de componentes

- **Servidor de computação:** [Licenças do servidor de computação](compute-server/licenses.md)
  aborda AGPLv3, MiniMax H3, IndexTTS, VGGT-1B e outros pesos de modelos
  baixados.
- **Ebi:** [Arte e fontes incluídas](ebi/development.md#bundled-artwork-and-fonts)
  aborda Microsoft Fluent UI System Icons, Google Material Symbols, RaTeX e
  fontes matemáticas do KaTeX.

Consulte a
[licença principal](https://github.com/soirihiroka/shrimply/blob/main/LICENSE),
a [licença do servidor de computação](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE)
e os [avisos de terceiros](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
do repositório para ver os termos completos.
