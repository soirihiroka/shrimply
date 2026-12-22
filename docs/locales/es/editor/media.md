# Multimedia

## Añadir archivos y formatos compatibles

Arrastra archivos a la [Línea de tiempo](timeline.md) o a la Bandeja de medios,
o selecciona una pista y elige **Añadir → Importar medios…** (o **Importar
subtítulos…** en una pista de subtítulos). Los archivos de vídeo y audio van en
pistas de vídeo o audio; los archivos WebVTT van en pistas de subtítulos.

### Pegar enlaces multimedia

En el escritorio, pega un enlace en la línea de tiempo y elige **Pegar texto** o **Pegar multimedia**. El archivo importado conserva la URL de origen. YouTube y X usan [yt-dlp](https://github.com/yt-dlp/yt-dlp#update) instalado en tu equipo. Actualízalo con tu gestor de paquetes. Para una página de Pixabay, elige la descarga en el navegador.

### Remultiplexado de MKV y WebM

Al abrir un archivo `.mkv` o `.webm`, se solicita confirmación antes de copiar
sus flujos sin pérdida a un nuevo `.mp4` en la misma carpeta (nunca se
sobrescriben archivos `.mp4` existentes). Tras la inserción, un cuadro de diálogo
permite conservar o eliminar el archivo original; conservar es la opción
predeterminada, y cancelar o fallar nunca lo elimina. Los archivos con códecs
incompatibles, adjuntos o paquetes alfa de VP9 no pueden remultiplexarse.

### Formatos compatibles

| Categoría | Formatos |
| --- | --- |
| Contenedores de vídeo en la línea de tiempo | MP4 y MOV |
| Entradas de vídeo remultiplexadas | MKV y WebM (copiados sin pérdida a MP4 al importar) |
| Códecs de vídeo | H.264/AVC, H.265/HEVC, AV1, VP8, VP9 y códecs compatibles con el decodificador por hardware FFmpeg de tu backend de GPU |
| RAW de cámara (complemento de escritorio) | RED R3D (`.r3d`) y Blackmagic RAW (`.braw`) mediante [Códecs no libres](integrations/nonfree-codecs.md) |
| Imágenes y documentos | JPEG, JPEG XL, PNG, WebP, HEIC/HEIF, AVIF, TIFF, BMP, GIF, SVG y PDF |
| Ilustraciones por capas | Photoshop (`.psd`) y Krita (`.kra`, estático o animado) |
| Audio | AAC, AIFF, ALAC, FLAC, M4A, MP3, Ogg, Opus y WAV |
| Subtítulos | WebVTT (`.vtt`) |
| Contenido 3D | OBJ, GLB, PLY y 3D Gaussian Splatting |
| Escenas procedimentales y externas | [Ebi](#ebi-clips) (`.ebi` / `.sanim`), [Blender](integrations/blender.md) (`.blend`) y [Manim](integrations/manim.md) (`.py`) |

Para convertir proyectos de otros editores de vídeo, consulta
[Importar](import.md). Para clips generados de voz, vídeo y audio, consulta
[IA local](integrations/local-ai.md) y [Google AI](integrations/google-ai.md).

## Krita e imágenes por capas

Los clips PSD y `.kra` muestran interruptores individuales de visibilidad de
capas en el Inspector. Los archivos `.kra` animados usan la frecuencia de
fotogramas y el rango de reproducción guardados en Krita, incluido el último
fotograma:

- Abre **Krita → Modo** en el Inspector para cambiar entre **Vídeo** (reproduce
  dibujos por fotograma, fotogramas clave de opacidad y máscaras animadas de
  Transformación libre) y **Fotograma único** (congela el fotograma y la máscara
  de transformación activos al guardar el archivo, manteniendo la duración del
  clip y los interruptores de capa).
- Los enlaces de audio de Krita se ignoran (importa los archivos de banda sonora
  por separado en una pista de audio). No se admiten las máscaras de deformación
  (warp), jaula (cage), licuar (liquify) ni malla (mesh).

## Clips de Ebi

Arrastra un archivo `.ebi` a una pista de vídeo o crea un script incrustado desde
**Bandeja de medios → + → Nuevo archivo de Ebi** (también funcionan los archivos
`.sanim` heredados). Guardar el script, un módulo importado o un archivo de datos
recarga el clip automáticamente:

- Los valores declarados con [`reflect(...)`](../ebi/variables.md#reflected-inputs)
  aparecen como controles del Inspector en Efecto, y los valores `export` / `sig`
  se conectan entre clips en Señales (o mediante `shrimply ebi get` y
  `shrimply ebi set`).
- Cambia a **Origen** en el Inspector para editar el script (y activa **Vista
  previa** para reproducir la escena aislada), o abre
  [Ámbitos](index.md#scopes-and-audio-monitor) para inspeccionar el Árbol de
  elementos de Ebi en vivo y seleccionar elementos en el lienzo.
- Las marcas con nombre [`wait_until("cue", at=...)`](../ebi/animation.md#sync-with-narration)
  aparecen en el borde inferior del clip. Arrastra un marcador horizontalmente en
  la línea de tiempo (o edita su marca de tiempo en el Inspector) para reajustar
  las pausas a la narración sin desplazar las marcas posteriores.

## Contenido 3D

Importa archivos `.obj`, `.glb`, `.ply` o 3D Gaussian Splatting en una pista de
vídeo, o crea una escena vacía con **Añadir → Añadir clip… → Escena 3D**. En las
escenas `.obj`, añade luces, planos de suelo y primitivas 3D mediante los
[modificadores de Escena 3D](effects.md#modifier-catalog). Para alinear la cámara
3D con vídeo real de otra pista, consulta
[seguimiento de cámara 3D](integrations/local-ai.md#segmentation-tracking-and-ocr).

## Subtítulos

Añade una pista de subtítulos y arrastra un archivo `.vtt` (**Añadir → Importar
subtítulos…**), crea bloques manualmente o transcribe una pista de audio con
[voz a texto de IA local](integrations/local-ai.md#speech-and-voice):

- Selecciona un clip de subtítulos para editar su texto y dirección de escritura
  (Horizontal, Vertical RTL, Vertical LTR, Rotado LTR, Rotado RTL) en **Texto**.
- Activa anulaciones de Diseño y Apariencia por clip (fuente, escala, colores de
  texto/fondo y estilo de borde) en **Efecto**.
- Configura el tamaño de fuente y el fondo de subtítulos para todo el proyecto en
  **Ajustes → Apariencia**, las etiquetas de idioma de pista en **Pista** y las
  opciones de salida de subtítulos en [Exportar](export.md#captions-and-plain-text).
