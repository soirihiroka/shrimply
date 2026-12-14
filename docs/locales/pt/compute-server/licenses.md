# Licenças do servidor de computação

O servidor de computação em si é licenciado sob a GNU Affero General Public License, versão 3 ou posterior. Consulte [compute-server/LICENSE](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE).

A aceleração por GPU depende do [CUDA Toolkit e driver de vídeo](https://docs.nvidia.com/cuda/eula/) da NVIDIA. O servidor também baixa pesos de modelos de terceiros sob demanda. Esses pesos mantêm seus próprios termos de licença e não são cobertos pela licença AGPL do servidor.

## Licenças restritas de modelos

<a id="minimax-h3-license"></a>

### MiniMax H3

Os pesos de geração de vídeo do MiniMax H3 são regidos pelo **MiniMax H3 Community License Agreement**. O uso é restrito ao seu Território Aplicável (Applicable Territory), que exclui a União Europeia, o Reino Unido, a Coreia do Sul e os Estados Unidos, com restrições adicionais sobre uso, distribuição e uso comercial. Leia a [licença original do MiniMax H3](https://huggingface.co/MiniMaxAI/MiniMax-H3/blob/main/LICENSE) antes de baixar o modelo.

<a id="indextts-license"></a>

### IndexTTS

O IndexTTS 2 e 2.5 são regidos pelo **bilibili Model Use License Agreement**. Leia o contrato antes de baixar os modelos:

- [Licença original do IndexTTS](https://github.com/index-tts/index-tts/blob/main/LICENSE)
- [Cópia incluída no Shrimply](https://github.com/soirihiroka/shrimply/blob/main/compute-server/src/api/tts/index_tts_2_0/LICENSE)

### VGGT-1B (VGGT-SLAM)

Os pesos dos modelos VGGT_SPARK e VGGT-1B são licenciados sob a **Creative Commons Attribution-NonCommercial 4.0 International (CC BY-NC 4.0)**.

## Outros modelos incluídos e avisos

Pesos de modelos e dependências adicionais — incluindo SAM 2.1 (Apache 2.0), PP-OCRv6 Small (Apache 2.0), COLMAP (BSD 3-Clause), VGGT-SLAM (BSD 2-Clause), SALAD (GPLv3) e Wan ([Wan 2.1 1.3B](https://huggingface.co/Wan-AI/Wan2.1-T2V-1.3B-Diffusers), [Wan 2.2 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B-Diffusers)) — são listados em [compute-server/THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/compute-server/THIRDPARTY.md).
