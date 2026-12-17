# Licencias

Shrimply es software libre bajo la licencia GNU General Public License,
versión 3 o posterior. El [servidor de cómputo](servers/compute-server.md) se
distribuye por separado bajo la licencia GNU Affero General Public License,
versión 3 o posterior.

Los backends de GPU opcionales, los códecs y los pesos de modelos descargados
tienen sus propios términos de licencia, que se aplican a esos componentes de
terceros y no son sustituidos por la licencia GPL o AGPL de Shrimply.

## Términos de SDK y códecs no libres

| Componente | Términos |
| --- | --- |
| Interfaces de GPU NVIDIA | Las funciones aceleradas por GPU utilizan [CUDA Toolkit y el controlador de pantalla](https://docs.nvidia.com/cuda/eula/), [OptiX SDK](https://developer.nvidia.com/designworks/optix/download), [Optical Flow SDK](https://developer.nvidia.com/optical-flow-sdk) y [Video Codec SDK](https://developer.nvidia.com/video-codec-sdk) de NVIDIA. Revisa los términos de NVIDIA antes de compilar o utilizar estas funciones. |
| RED R3D y Blackmagic RAW | El proceso de trabajo de códecs y el crate de IPC tienen licencia MIT. Cada SDK de proveedor y entorno de ejecución redistribuible conserva sus propios términos: [RED R3D SDK License Agreement](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement) y [Blackmagic RAW SDK Agreement](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2). Consulta [Códecs no libres](editor/integrations/nonfree-codecs.md) para ver la configuración. |
| FDK AAC | Las compilaciones opcionales con FDK AAC conllevan requisitos independientes de aviso, disponibilidad del código fuente y patentes conforme a la [licencia de FDK AAC](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE). En su lugar, las exportaciones estándar de Shrimply enlazan la biblioteca libre Shrimply AAC. |

## Servidor de cómputo y pesos de modelos

El servidor de cómputo en sí está licenciado bajo la GNU Affero General Public
License, versión 3 o posterior
([compute-server/LICENSE](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE)).
Los pesos de modelos de terceros descargados conservan sus propios acuerdos de
licencia:

<a id="minimax-h3-license"></a>

### MiniMax H3

Los pesos de generación de vídeo de MiniMax H3 se rigen por el **MiniMax H3
Community License Agreement**. El uso está restringido a su Territorio Aplicable
(que excluye la Unión Europea, el Reino Unido, Corea del Sur y los Estados
Unidos), con restricciones adicionales sobre el uso, la distribución y el uso
comercial. Lee la [licencia original de MiniMax H3](https://huggingface.co/MiniMaxAI/MiniMax-H3/blob/main/LICENSE)
antes de descargar el modelo.

<a id="indextts-license"></a>

### IndexTTS

IndexTTS 2 y 2.5 se rigen por el **bilibili Model Use License Agreement**.
Lee el acuerdo antes de descargar los modelos:

- [Licencia original de IndexTTS](https://github.com/index-tts/index-tts/blob/main/LICENSE)
- [Copia incluida en Shrimply](https://github.com/soirihiroka/shrimply/blob/main/compute-server/src/api/tts/index_tts_2_0/LICENSE)

### VGGT-1B (VGGT-SLAM)

Los pesos de los modelos VGGT_SPARK y VGGT-1B están licenciados bajo **Creative
Commons Attribution-NonCommercial 4.0 International (CC BY-NC 4.0)**.

### Otros modelos y avisos

Otros pesos de modelos y dependencias —incluidos SAM 2.1 (Apache 2.0),
PP-OCRv6 Small (Apache 2.0), COLMAP (BSD 3-Clause), VGGT-SLAM (BSD 2-Clause),
SALAD (GPLv3) y Wan ([Wan 2.1 1.3B](https://huggingface.co/Wan-AI/Wan2.1-T2V-1.3B-Diffusers),
[Wan 2.2 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B-Diffusers))— se
enumeran en
[compute-server/THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/compute-server/THIRDPARTY.md).

## Recursos gráficos y fuentes incluidos en Ebi

Ebi incluye catálogos de iconos y fuentes matemáticas de terceros bajo licencias
de código abierto; consulta
[Desarrollo de Ebi](ebi/development.md#bundled-artwork-and-fonts) para ver los
enlaces a los avisos de Microsoft Fluent UI System Icons, Google Material
Symbols, RaTeX y las fuentes de KaTeX, y consulta la
[licencia principal](https://github.com/soirihiroka/shrimply/blob/main/LICENSE)
y los [avisos de terceros](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
del repositorio para conocer los términos completos.
