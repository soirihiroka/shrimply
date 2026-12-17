# Licenças

O Shrimply é um software livre licenciado sob a GNU General Public License,
versão 3 ou posterior. O [servidor de computação](servers/compute-server.md) é
licenciado separadamente sob a GNU Affero General Public License, versão 3 ou
posterior.

Backends de GPU opcionais, codecs e pesos de modelos baixados possuem seus
próprios termos de licença, que se aplicam a esses componentes de terceiros e
não são substituídos pela licença GPL ou AGPL do Shrimply.

## Termos de SDKs e codecs não livres

| Componente | Termos |
| --- | --- |
| Interfaces de GPU NVIDIA | Os recursos acelerados por GPU usam o [CUDA Toolkit e o driver de vídeo](https://docs.nvidia.com/cuda/eula/), o [OptiX SDK](https://developer.nvidia.com/designworks/optix/download), o [Optical Flow SDK](https://developer.nvidia.com/optical-flow-sdk) e o [Video Codec SDK](https://developer.nvidia.com/video-codec-sdk) da NVIDIA. Analise os termos da NVIDIA antes de compilar ou usar esses recursos. |
| RED R3D e Blackmagic RAW | O worker de codecs e a crate de IPC são licenciados sob a licença MIT. Cada SDK de fornecedor e runtime redistribuível mantém seus próprios termos: [RED R3D SDK License Agreement](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement) e [Blackmagic RAW SDK Agreement](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2). Consulte [Codecs não livres](editor/integrations/nonfree-codecs.md) para ver a configuração. |
| FDK AAC | Compilações opcionais com FDK AAC trazem requisitos separados de aviso, disponibilidade de código-fonte e patentes sob a [licença do FDK AAC](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE). As exportações padrão do Shrimply vinculam, em vez disso, a biblioteca livre Shrimply AAC. |

## Servidor de computação e pesos de modelos

O servidor de computação em si é licenciado sob a GNU Affero General Public
License, versão 3 ou posterior
([compute-server/LICENSE](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE)).
Pesos de modelos de terceiros baixados mantêm seus próprios contratos de
licença:

<a id="minimax-h3-license"></a>

### MiniMax H3

Os pesos de geração de vídeo do MiniMax H3 são regidos pelo **MiniMax H3
Community License Agreement**. O uso é restrito ao seu Território Aplicável (que
exclui a União Europeia, o Reino Unido, a Coreia do Sul e os Estados Unidos),
com restrições adicionais sobre uso, distribuição e uso comercial. Leia a
[licença original do MiniMax H3](https://huggingface.co/MiniMaxAI/MiniMax-H3/blob/main/LICENSE)
antes de baixar o modelo.

<a id="indextts-license"></a>

### IndexTTS

O IndexTTS 2 e 2.5 são regidos pelo **bilibili Model Use License Agreement**.
Leia o contrato antes de baixar os modelos:

- [Licença original do IndexTTS](https://github.com/index-tts/index-tts/blob/main/LICENSE)
- [Cópia incluída no Shrimply](https://github.com/soirihiroka/shrimply/blob/main/compute-server/src/api/tts/index_tts_2_0/LICENSE)

### VGGT-1B (VGGT-SLAM)

Os pesos dos modelos VGGT_SPARK e VGGT-1B são licenciados sob a **Creative
Commons Attribution-NonCommercial 4.0 International (CC BY-NC 4.0)**.

### Outros modelos e avisos

Pesos de modelos e dependências adicionais — incluindo SAM 2.1 (Apache 2.0),
PP-OCRv6 Small (Apache 2.0), COLMAP (BSD 3-Clause), VGGT-SLAM (BSD 2-Clause),
SALAD (GPLv3) e Wan ([Wan 2.1 1.3B](https://huggingface.co/Wan-AI/Wan2.1-T2V-1.3B-Diffusers),
[Wan 2.2 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B-Diffusers)) — são
listados em
[compute-server/THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/compute-server/THIRDPARTY.md).

## Arte e fontes incluídas no Ebi

O Ebi inclui catálogos de ícones e fontes matemáticas de terceiros sob licenças
de código aberto; consulte
[Desenvolvimento do Ebi](ebi/development.md#bundled-artwork-and-fonts) para
links aos avisos de Microsoft Fluent UI System Icons, Google Material Symbols,
RaTeX e fontes KaTeX, e consulte a
[licença principal](https://github.com/soirihiroka/shrimply/blob/main/LICENSE)
e os [avisos de terceiros](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
do repositório para ver os termos completos.
