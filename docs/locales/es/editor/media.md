# Multimedia

## Añadir archivos y formatos compatibles

Arrastra archivos a la [Línea de tiempo](timeline.md) o a la Bandeja de medios,
o selecciona una pista y elige **Añadir → Importar contenido multimedia…** (o **Importar
subtítulos…** en una pista de subtítulos). Los archivos de vídeo y audio van en
pistas de vídeo o audio; los archivos WebVTT van en pistas de subtítulos.

### Pegar enlaces multimedia

En escritorio, pega un enlace de vídeo de YouTube o X (Twitter) o un enlace directo a un archivo de Pixabay en la línea de tiempo. **Pegar texto** inserta el texto original en el cabezal de reproducción. **Pegar multimedia** importa un archivo en esa posición y registra el enlace público en **URL de origen** en la Bandeja de medios. Los proyectos compartidos suben el archivo importado mediante la sincronización normal.

- **YouTube y X** usan el [ejecutable yt-dlp](https://github.com/yt-dlp/yt-dlp#installation) en tu PATH. Para usar una instalación específica, introduce su ruta absoluta en **Configuración → Integraciones → yt-dlp**. Flatpak usa la instalación del host. Instala FFmpeg para combinar audio y vídeo. Para compatibilidad completa con YouTube, instala [yt-dlp-ejs y un entorno de ejecución compatible](https://github.com/yt-dlp/yt-dlp/wiki/EJS) como Deno o Node.js. Los ejecutables oficiales de yt-dlp incluyen yt-dlp-ejs. Shrimply ignora los archivos de configuración personales de yt-dlp e importa un único vídeo grabado.
- **Pixabay** admite archivos multimedia directos en `cdn.pixabay.com` y enlaces de descarga bajo `pixabay.com/get/`. Las páginas de elementos de Pixabay no se pueden importar como medios.

Shrimply inicia el yt-dlp instalado para cada pegado de medios de YouTube o X. Si un sitio cambia, [actualiza yt-dlp](https://github.com/yt-dlp/yt-dlp#update) con el gestor de paquetes que usaste para instalarlo, o ejecuta `yt-dlp -U` para un binario independiente oficial. Puedes seguir usando la misma versión de Shrimply.

### Remultiplexado de MKV y WebM

Puedes añadir archivos MKV y WebM directamente a la línea de tiempo. Cuando [importas una línea de tiempo](interchange.md) desde otro editor, Shrimply copia los flujos a un archivo MP4 o MKV compatible. El original permanece en su sitio. Si una copia fuera a perder una pista, un canal alfa o datos de paquetes complementarios, la importación se detiene.

### Formatos compatibles

| Categoría | Formatos |
| --- | --- |
| Contenedores de vídeo en la línea de tiempo | MP4, MOV, MKV, WebM |
| Códecs de vídeo | H.264/AVC, H.265/HEVC, AV1, VP8, VP9 y códecs compatibles con el decodificador por hardware FFmpeg de tu backend de GPU |
| RAW de cámara (complemento de escritorio) | RED R3D (`.r3d`) y Blackmagic RAW (`.braw`) mediante [Códecs no libres](integrations/nonfree-codecs.md) |
| Imágenes y documentos | JPEG, JPEG XL, PNG, WebP, HEIC/HEIF, AVIF, TIFF, BMP, GIF, SVG y PDF |
| Ilustraciones por capas | Photoshop (`.psd`) y Krita (`.kra`, estático o animado) |
| Audio | AAC, AIFF, ALAC, FLAC, M4A, MP3, Ogg, Opus y WAV |
| Subtítulos | WebVTT (`.vtt`) |
| Contenido 3D | OBJ, GLB, PLY y 3D Gaussian Splatting |
| Escenas procedimentales y externas | [Ebi](#ebi-clips) (`.ebi` / `.sanim`), [Blender](integrations/blender.md) (`.blend`) y [Manim](integrations/manim.md) (`.py`) |

Para convertir proyectos de otros editores de vídeo, consulta
[Importar](interchange.md). Para clips generados de voz, vídeo y audio, consulta
[IA local](integrations/local-ai.md) y [Google AI](integrations/google-ai.md).

## Krita e imágenes por capas

Los clips PSD y `.kra` muestran interruptores individuales de visibilidad de
capas en el Inspector. Los archivos `.kra` animados usan la frecuencia de
fotogramas y el rango de reproducción guardados en Krita, incluido el último
fotograma:

- Abre **Krita → Modo** en el Inspector para cambiar entre **Vídeo** (reproduce
  dibujos por fotograma, fotogramas clave de opacidad y máscaras animadas de
  Transformación libre) y **Un solo fotograma** (congela el fotograma y la máscara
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

Importa archivos `.obj`, `.glb`, `.ply` o 3D Gaussian Splatting en una pista de vídeo, o crea una escena vacía con **Añadir → Añadir clip… → Escena 3D**. En escenas `.obj`, añade luces, planos de suelo y primitivas 3D mediante los [modificadores de Escena 3D](effects.md#modifier-catalog). Para igualar la cámara 3D con metraje real en otra pista, consulta [seguimiento de cámara 3D](integrations/local-ai.md#segmentation-tracking-and-ocr).

Selecciona un clip de Escena 3D y abre **Estilo de renderizado → Renderizador de escenas** para elegir cómo dibuja Shrimply la escena en la vista previa y al exportar. **Trazado de rayos** es la opción predeterminada. Admite todos los tipos de cámara, iluminación ambiental, planos de suelo, sombras, reflejos y los sombreadores PBR, Toon y Profundidad.

Con una cámara en perspectiva u ortográfica, elige **Rasterización** para mallas con prueba de profundidad, formas 3D y texto 3D. Este modo usa iluminación difusa, colores de vértices y texturas de color base. Para una cámara con seguimiento, la proyección debe mantenerse en perspectiva durante todo el clip. Vuelve a cambiar a **Trazado de rayos** para restaurar los ajustes guardados de trazado de rayos.

## Subtítulos

Añade una pista de subtítulos y arrastra un archivo `.vtt` (**Añadir → Importar
subtítulos…**), crea bloques manualmente o transcribe una pista de audio con
[voz a texto de IA local](integrations/local-ai.md#speech-and-voice):

- Selecciona un clip de subtítulos para editar su texto y dirección de escritura
  (Horizontal, Vertical RTL, Vertical LTR, Rotado LTR, Rotado RTL) en **Texto**.
- Activa anulaciones de Diseño y Apariencia por clip (fuente, escala, colores de
  texto/fondo y estilo de borde) en **Efecto**.
- Configura el tamaño de fuente y el fondo de subtítulos para todo el proyecto en
  **Configuración → Apariencia**, las etiquetas de idioma de pista en **Pista** y las
  opciones de salida de subtítulos en [Exportar](export.md#captions-and-plain-text).
