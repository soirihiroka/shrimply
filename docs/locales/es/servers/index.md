# Servidores

Shrimply edita y exporta de forma local sin necesidad de servidor. Dos
servidores autoalojados opcionales, ambos configurados en
**Configuración → Servidores**, añaden edición compartida e inferencia remota en
GPU.

| Servidor | Sección de configuración | Propósito | Puerto predeterminado | Inicio de sesión |
| --- | --- | --- | --- | --- |
| [Servidor de proyectos](project-server.md) | Servidores de proyectos | Proyectos compartidos, historial de revisiones, medios sincronizados y retransmisión de captura en vivo | `27486` | Usuario y contraseña |
| [Servidor de cómputo](compute-server.md) | Servidores de inferencia | Voz a texto, texto a voz, conversión de voz, OCR en vista previa, segmentación SAM 2, seguimiento de cámara 3D y generación de vídeo | `27487` | Ninguno (red de confianza o proxy) |

## Qué servidor ejecutar

- La edición local individual no necesita ninguno de los dos servidores.
- Ejecuta un [Servidor de proyectos](project-server.md) para colaborar en líneas
  de tiempo compartidas, sincronizar medios entre equipos o gestionar revisiones
  de proyectos desde la [CLI](../editor/cli.md).
- Ejecuta un [Servidor de cómputo](compute-server.md) en una máquina Linux
  x86-64 (con una GPU NVIDIA para modelos CUDA, o solo CPU para los modelos
  compatibles) y añádelo en **Configuración → Servidores → Servidores de inferencia**.
  Para generar vídeo y audio en la nube sin alojar un servidor, utiliza una
  [clave de API de Google AI](../editor/integrations/google-ai.md).

Para compilar o ejecutar cualquiera de los servidores desde el código fuente,
consulta [Desarrollo de servidores](development.md).
