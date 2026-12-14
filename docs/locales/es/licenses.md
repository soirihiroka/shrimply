# Licencias

Shrimply es software libre bajo la licencia GNU General Public License,
versión 3 o posterior. El servidor de cómputo se distribuye por separado bajo la
licencia GNU Affero General Public License, versión 3 o posterior.

Algunas funciones opcionales y backends de GPU dependen de SDK de proveedores,
entornos de ejecución o pesos de modelos con términos de licencia independientes.
Dichos términos se aplican a los componentes de terceros y no son sustituidos
por la licencia GPL o AGPL de Shrimply.

## Términos de SDK y códecs no libres

| Componente | Términos |
| --- | --- |
| Interfaces de GPU NVIDIA | Las funciones aceleradas por GPU utilizan [CUDA Toolkit y el controlador de pantalla](https://docs.nvidia.com/cuda/eula/), [OptiX SDK](https://developer.nvidia.com/designworks/optix/download), [Optical Flow SDK](https://developer.nvidia.com/optical-flow-sdk) y [Video Codec SDK](https://developer.nvidia.com/video-codec-sdk) de NVIDIA. Revisa los términos de NVIDIA antes de compilar o utilizar estas funciones. |
| RED R3D y Blackmagic RAW | El proceso de trabajo de códecs y el crate de IPC tienen licencia MIT. Cada SDK de proveedor y entorno de ejecución redistribuible conserva sus propios términos: [RED R3D SDK License Agreement](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement) y [Blackmagic RAW SDK Agreement](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2). Consulta [Códecs no libres](editor/integrations/nonfree-codecs.md) para ver la configuración. |
| FDK AAC | Las compilaciones opcionales con FDK AAC conllevan requisitos independientes de aviso, disponibilidad del código fuente y patentes conforme a la [licencia de FDK AAC](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE). En su lugar, las exportaciones estándar de Shrimply enlazan la biblioteca libre Shrimply AAC. |

## Licencias de otros componentes

- **Servidor de cómputo:** [Licencias del servidor de cómputo](compute-server/licenses.md)
  cubre AGPLv3, MiniMax H3, IndexTTS, VGGT-1B y otros pesos de modelos
  descargados.
- **Ebi:** [Recursos gráficos y fuentes incluidos](ebi/development.md#bundled-artwork-and-fonts)
  cubre Microsoft Fluent UI System Icons, Google Material Symbols, RaTeX y
  las fuentes matemáticas de KaTeX.

Consulta la
[licencia principal](https://github.com/soirihiroka/shrimply/blob/main/LICENSE),
la [licencia del servidor de cómputo](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE)
y los [avisos de terceros](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)
del repositorio para conocer los términos completos.
