# Edición

Crea un proyecto, establece el tamaño del lienzo y la frecuencia de fotogramas,
y luego añade contenido multimedia a la línea de tiempo.

## Espacio de trabajo

La **vista previa** muestra la edición. La **línea de tiempo** organiza los
clips. Selecciona un clip para cambiar sus ajustes en el **inspector**.

## Pistas

| Pista | Contiene |
| --- | --- |
| Vídeo | Metraje, imágenes, texto y elementos visuales generados. Las pistas superiores se dibujan sobre las inferiores. |
| Audio | Sonido, grabaciones y voz generada. |
| Subtítulos | Subtítulos cronometrados que puedes renderizar o [exportar por separado](#captions-and-plain-text). |
| Comentarios | Notas en la línea de tiempo excluidas de la vista previa y la exportación. |

## Edición en la línea de tiempo

- Arrastra un clip para moverlo. Arrastra un borde para recortarlo.
- Pulsa <kbd>S</kbd> para dividir en el cabezal de reproducción o <kbd>Q</kbd> para hacer un recorte en rizo.
- Usa **Agrupar** para mover clips relacionados juntos o **Plegar secuencia** para anidarlos en la línea de tiempo.

## Multimedia y formatos compatibles

Mueve el cabezal de reproducción al tiempo de inicio deseado, selecciona la pista
de destino y haz clic en <img class="action-icon" src="../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/value-increase-symbolic.svg" alt="Añadir"> **Añadir**
en los controles de esa pista para elegir
<img class="action-icon" src="../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/document-open-symbolic.svg" alt="Importar"> **Importar contenido multimedia…**
o **Importar subtítulos…**, o bien arrastra archivos directamente a la línea de
tiempo. Si hay varias pistas de ese tipo seleccionadas, el archivo se coloca en
todas ellas.

Los archivos de vídeo y audio solo se pueden importar a pistas de vídeo o audio.
Los archivos WebVTT solo se pueden importar a pistas de subtítulos. Las
importaciones de MKV y WebM piden confirmación antes de remultiplexar sin
pérdidas a MP4 en el directorio del archivo de origen. Nunca se sobrescribe un
MP4 existente. La línea de tiempo usa el nuevo MP4 y, tras una importación
correcta, un cuadro de diálogo ofrece conservar o eliminar el original
(conservarlo es la opción predeterminada; cancelar o un fallo nunca lo elimina).

### Formatos compatibles

| Tipo | Formatos |
| --- | --- |
| Contenedores de vídeo para la línea de tiempo | MP4 y MOV |
| Entradas de vídeo que requieren remultiplexado | MKV y WebM. Shrimply copia las transmisiones comprimidas en un MP4 e inserta ese archivo. La importación falla si hay códecs incompatibles, adjuntos o datos de paquetes suplementarios como la transparencia de WebM VP9. |
| Códecs de vídeo | H.264/AVC, H.265/HEVC, AV1, VP8, VP9 y otros códecs compatibles con el decodificador de hardware FFmpeg del backend de GPU activo |
| RAW de cámara (complemento opcional) | Blackmagic RAW (`.braw`) y RED (`.r3d`) mediante [Códecs no libres](integrations/nonfree-codecs.md) |
| Imágenes y documentos | JPEG, JPEG XL, PNG, WebP, HEIC/HEIF, AVIF, TIFF, BMP, GIF, SVG y PDF |
| Audio | AAC, AIFF, ALAC, FLAC, M4A, MP3, Ogg, Opus y WAV |
| Subtítulos | WebVTT |
| Imágenes con capas | PSD y Krita |
| Contenido 3D | OBJ, GLB y PLY |
| Escenas externas y procedimentales | [Blender](integrations/blender.md), [Manim](integrations/manim.md) y [Ebi](#ebi-clips) |

La reproducción y decodificación de vídeo requieren una GPU compatible.
Consulta los [requisitos de plataforma](install.md). Para convertir líneas de
tiempo existentes de otros editores, consulta [Importar](import.md).

### Clips de Ebi

Arrastra un archivo `.ebi` a una pista de vídeo (también se admite la extensión
antigua `.sanim`). Al guardar el script, un módulo importado o un archivo de
datos se actualiza el clip. Extiende el clip si la animación se alarga. Los
valores expuestos con [`reflect(...)`](../ebi/variables.md#reflected-inputs)
aparecen en el inspector.

En la CLI, usa `shrimply ebi get --help` y `shrimply ebi set --help` para
inspeccionar o cambiar los parámetros reflejados.

### Crear y grabar contenido multimedia

- **Crear contenido multimedia:** Usa **Añadir** en un punto vacío de una pista.
  Los nuevos elementos se detienen antes del siguiente clip. La síntesis de voz
  y la generación de vídeo requieren un
  [servidor de cómputo](../compute-server/install.md).
- **Grabación de pantalla:** En una pista de vídeo, abre el selector de captura
  del sistema y se detiene antes del siguiente clip de esa pista.
- **Micrófono:** En una pista de audio, graba desde la entrada predeterminada.

La reproducción avanza mientras se graba y el clip grabado comienza en la
posición original del cabezal de reproducción.

## Modificadores, fotogramas clave y transiciones

Los modificadores se ejecutan de arriba a abajo. Selecciona un clip para ver sus
modificadores disponibles en el inspector. Usa **Pegar modificadores** para
reutilizar una pila copiada en otro clip.

- **Fotogramas clave y animación:** Añade un fotograma clave en el cabezal de
  reproducción y luego usa el gráfico de fotogramas clave para ajustar el tiempo
  y la interpolación. Usa [expresiones de propiedad](../ebi/expressions.md) para
  animación procedimental.
- **Reproducción:** Usa **Opciones → Reproducción → Frecuencia de fotogramas**
  para limitar la frecuencia con la que se actualizan un clip visual y sus
  propiedades con fotogramas clave. Elige **Nativa** para la cadencia habitual
  del origen. El límite se aplica en la vista previa y en la exportación, y el
  gráfico de fotogramas clave conserva su sincronización en la línea de tiempo.
  El panel de Reproducción también ofrece velocidad y repetición donde sea
  compatible.
- **Modificadores de vídeo:** Los modificadores vectoriales funcionan en trazados
  y los modificadores rasterizados funcionan en píxeles. Un modificador que
  convierte entre ambos cambia qué modificadores pueden seguirle.
- **Transiciones:** Arrastra hacia dentro desde la esquina **superior izquierda**
  o **superior derecha** de un clip de vídeo o audio para añadir un fundido de
  entrada o salida, y arrastra el tirador interior para cambiar su tamaño. Para
  añadir una transición entre clips, haz clic en la **parte superior del corte**
  donde se tocan dos clips en la misma pista (borra primero los fundidos de
  borde independientes), arrastra cualquiera de los tiradores exteriores para
  redimensionarla o haz clic en ella para editar los ajustes en el inspector.

## Exportar

<span id="export-types"></span>

### Vídeo y animación

| Códec de vídeo | Tipos de archivo | Codificadores por hardware | Transparencia |
| --- | --- | --- | --- |
| H.264, H.265 | MP4, MOV, MKV, AVI | NVIDIA NVENC (Linux y Windows), VA-API (AMD e Intel en Linux), VideoToolbox (macOS), MediaCodec (Android) | No |
| AV1 | MP4, MKV, WebM, AVI | NVIDIA NVENC (Linux y Windows) | No |
| VP8 | MKV, WebM, AVI | Solo CPU | MKV y WebM |
| VP9 | MP4, MKV, WebM, AVI | Solo CPU | MKV y WebM |
| ProRes | MOV, MKV, AVI | Solo CPU | Perfiles 4444 y 4444 XQ |
| PNG | MOV, MKV, AVI | Solo CPU | Sí |
| QuickTime Animation | MOV | Solo CPU | Sí |
| FFV1 | MP4, MOV, MKV, AVI | Solo CPU | Sí |
| PNG animado | APNG | Solo CPU | Sí |
| GIF | GIF | Solo CPU | Alfa de fondo inferior a 128 |

La disponibilidad del codificador depende de tu compilación y dispositivo.
H.264, H.265 y AV1 también tienen codificadores por software. Android puede usar
codificadores MediaCodec por software para H.264 y H.265 cuando el dispositivo
los proporciona.

### Audio

| Códec de audio | Archivos de audio independientes | Contenedores de vídeo |
| --- | --- | --- |
| Shrimply AAC, AAC (FFmpeg) | Ninguno | MP4, MOV, MKV, AVI |
| AudioToolbox AAC (macOS) | Ninguno | MP4, MOV, MKV |
| Opus | Opus, Ogg | MP4, MKV, WebM |
| PCM (16 bits) | WAV | MP4, MOV, MKV, AVI |
| FLAC | FLAC, Ogg | MKV, AVI |
| MP3 | MP3 | MKV, AVI |
| Vorbis | Ogg | MKV, WebM |

### Subtítulos y texto sin formato

| Formato u opción | Salida |
| --- | --- |
| **YTT** | Estilo, ubicación, anotaciones ruby e intervalos temporizados de YouTube. |
| **ASS** | Estilo, ubicación, rotación y apariciones temporizadas. El texto vertical se convierte en horizontal. |
| **WebVTT** | Énfasis, anotaciones ruby, temporización interna del bloque, CSS compatible y ubicación. El texto rotado se convierte en horizontal. |
| **SRT** | Texto y énfasis. Las anotaciones ruby se convierten en `base (annotation)`. |
| **TXT** | Texto de los subtítulos con saltos de línea y líneas en blanco entre subtítulos. |
| **Pistas** | Combina las pistas activadas o exporta un archivo por pista como `name-track-N.extension`. Los subtítulos en blanco se omiten. |

<span id="command-line-rendering"></span>
Para renderizar desde la terminal sin interfaz gráfica, consulta [CLI](cli.md#render-a-project).
