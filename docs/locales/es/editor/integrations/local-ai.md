# IA local

Shrimply funciona en local sin activar ningún servicio de IA. Las herramientas
opcionales de voz, generación, segmentación, seguimiento de cámara y OCR se
ejecutan en un [servidor de cómputo](../../servers/compute-server.md)
autohospedado. Para generar vídeo y audio en la nube sin alojar un servidor con
GPU, consulta [Google AI](google-ai.md).

## Conectar un servidor de inferencia

Ejecuta un [servidor de cómputo](../../servers/compute-server.md), añade su URL
(por ejemplo `http://127.0.0.1:27487`) en **Configuración → Servidores → Servidores de inferencia** y selecciona el dispositivo activo en **Cómputo**.

## Habla y voz

| Herramienta | Cómo usarla | Backend |
| --- | --- | --- |
| Transcribir | Haz clic derecho en un clip de audio o en una pista de audio de la línea de tiempo y elige **Transcribir** para generar [subtítulos](../media.md#captions) sincronizados. | Servidor de inferencia (CUDA o CPU) |
| Texto a voz | En una pista de audio, elige **Añadir → Añadir clip… → Texto a voz**, selecciona un modelo y un clip de referencia opcional en Efecto, y haz clic en **Generar**. | Servidor de inferencia (CUDA o CPU) |
| Generar voz | Selecciona clips de subtítulos (o haz clic derecho en una pista de subtítulos) y elige **Generar voz** para sintetizar audio ajustado a la duración de cada subtítulo. | Servidor de inferencia (CUDA o CPU) |
| Cambio de voz | Añade el [modificador](../effects.md#modifier-catalog) de audio Cambio de voz a un clip de audio y selecciona un modelo de voz de Pneuma. | Servidor de inferencia (CUDA o CPU) |

## Generación de vídeo y audio

En una pista de vídeo o audio, elige **Añadir → Añadir clip… → Generación de
vídeo** o **Generación de audio**. Elige un modelo del servidor de inferencia
(CUDA) en la pestaña Efecto del Inspector, introduce tu instrucción y los clips
multimedia de referencia que necesites, y haz clic en **Generar** (**Volver a generar**
sustituye el clip generado).

## Segmentación, seguimiento y OCR

| Herramienta | Cómo usarla | Backend |
| --- | --- | --- |
| Segment Anything 2 | Añade el [modificador](../effects.md#three-ways-to-mask) ráster Segment Anything 2 (o Relleno transparente), coloca puntos de primer plano/fondo o un recuadro en el lienzo de vista previa y haz clic en **Analizar**. | Servidor de inferencia (CUDA o CPU) |
| Seguimiento de cámara 3D | En una [escena 3D, un archivo `.obj` o un clip de Gaussian Splatting](../media.md#3d-content), cambia **Fuente de cámara** de Personalizado a una pista visual, elige COLMAP o VGGT-SLAM y haz clic en **Analizar**. | Servidor de inferencia (COLMAP: CUDA/CPU; VGGT-SLAM: CUDA) |
| Selección de texto en la vista previa | Pausa la reproducción, haz clic en Selección de texto en el [panel izquierdo de la vista previa](../index.md#preview-tool-rail) y arrastra sobre el texto del fotograma de vídeo para copiarlo (<kbd>Ctrl+C</kbd> / <kbd>⌘C</kbd>). | Servidor de inferencia (CUDA o CPU) |
