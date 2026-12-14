# Licencias del servidor de cómputo

El servidor de cómputo en sí está licenciado bajo la GNU Affero General Public License, versión 3 o posterior. Consulta [compute-server/LICENSE](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE).

La aceleración por GPU se basa en el [CUDA Toolkit y el controlador de pantalla de NVIDIA](https://docs.nvidia.com/cuda/eula/). El servidor también descarga pesos de modelos de terceros bajo demanda. Estos pesos conservan sus propios términos de licencia y no están cubiertos por la licencia AGPL del servidor.

## Licencias de modelos restringidos

<a id="minimax-h3-license"></a>

### MiniMax H3

Los pesos de generación de vídeo de MiniMax H3 se rigen por el **MiniMax H3 Community License Agreement**. El uso está restringido a su Territorio Aplicable, que excluye la Unión Europea, el Reino Unido, Corea del Sur y los Estados Unidos, con restricciones adicionales sobre el uso, la distribución y el uso comercial. Lee la [licencia original de MiniMax H3](https://huggingface.co/MiniMaxAI/MiniMax-H3/blob/main/LICENSE) antes de descargar el modelo.

<a id="indextts-license"></a>

### IndexTTS

IndexTTS 2 y 2.5 se rigen por el **bilibili Model Use License Agreement**. Lee el acuerdo antes de descargar los modelos:

- [Licencia original de IndexTTS](https://github.com/index-tts/index-tts/blob/main/LICENSE)
- [Copia incluida en Shrimply](https://github.com/soirihiroka/shrimply/blob/main/compute-server/src/api/tts/index_tts_2_0/LICENSE)

### VGGT-1B (VGGT-SLAM)

Los pesos de los modelos VGGT_SPARK y VGGT-1B están licenciados bajo **Creative Commons Attribution-NonCommercial 4.0 International (CC BY-NC 4.0)**.

## Otros modelos incluidos y avisos

Otros pesos de modelos y dependencias —incluidos SAM 2.1 (Apache 2.0), PP-OCRv6 Small (Apache 2.0), COLMAP (BSD 3-Clause), VGGT-SLAM (BSD 2-Clause), SALAD (GPLv3) y Wan ([Wan 2.1 1.3B](https://huggingface.co/Wan-AI/Wan2.1-T2V-1.3B-Diffusers), [Wan 2.2 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B-Diffusers))— se registran en [compute-server/THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/compute-server/THIRDPARTY.md).
