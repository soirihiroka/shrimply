# Kdenlive

Shrimply importa y exporta archivos de proyecto de Kdenlive (`.kdenlive`, MLT XML).
La importación utiliza las rutas de los archivos multimedia originales e ignora
los archivos proxy; la exportación escribe un proyecto `.kdenlive` autónomo que
hace referencia a tus archivos multimedia locales. Consulta
[Intercambio de líneas de tiempo](../interchange.md#media-handling) para el
manejo de rutas de medios y MKV/WebM.

Solo se transfieren las filas **Compatible** y **Aproximado**; todo lo demás se
omite.

## Proyecto y línea de tiempo

| Función de Kdenlive | Importación | Exportación | Notas |
| --- | --- | --- | --- |
| Frecuencia de fotogramas y tamaño del lienzo | Compatible | Compatible | Se leen y escriben en el `<profile>` de MLT. |
| Relación de aspecto de píxeles, modo de escaneo, metadatos de color, nombre del perfil y ajustes de audio | No importado | No exportado | Shrimply mantiene sus propios valores predeterminados al importar y escribe metadatos 709 progresivos de píxeles cuadrados al exportar. |
| Nombre del proyecto | Aproximado | Compatible | La importación usa el nombre del archivo `.kdenlive`; la exportación escribe el nombre del proyecto de Shrimply en el tractor de la secuencia principal. |
| Orden de las pistas de vídeo y audio | Compatible | Compatible | Las pistas negras y de vista previa de la línea de tiempo se ignoran al importar; la exportación crea un `black_track` estándar más los tractores de pistas de audio y vídeo. |
| Estado de activación de la pista | Compatible | Compatible | Se asigna hacia y desde el atributo `hide` de MLT (`audio`, `video` o `both`). |
| Ganancia de audio de la pista | Aproximado | Compatible | Los filtros constantes de `volume` / `gain` de la pista se asignan directamente hacia y desde la ganancia de pista de audio de Shrimply. |
| Huecos, posiciones de clips, recortes de entrada/salida y duraciones de origen | Compatible | Compatible | Las posiciones, los huecos `<blank>` y los recortes inclusivos `in`/`out` de MLT siguen la frecuencia de fotogramas del proyecto. |
| Ambos carriles de una pista de Kdenlive | Aproximado | No exportado | Al importar, cada carril no vacío pasa a ser su propia pista y se descartan las mezclas entre carriles. |
| Secuencias anidadas | Aproximado | Aproximado | Las secuencias anidadas usadas se convierten en secuencias plegadas al importar y en secuencias `<tractor>` anidadas en `main_bin` al exportar. |
| Mezclas, fundidos cruzados, cortinillas y composiciones | No importado | No exportado | Se omiten las mezclas y composiciones a nivel de pista; se admiten los fundidos de borde de clip (ver Efectos de vídeo/audio más abajo). |
| Guías de línea de tiempo y marcadores de clip | Aproximado | Aproximado | Las guías de secuencia y los colores de categoría se asignan hacia y desde comentarios de línea de tiempo; los marcadores de clip se adjuntan mediante `kdenlive:markers`. Las guías puntuales usan un fotograma al importar. |
| Grupos de clips, zonas, notas, carpetas de bandeja, miniaturas y clips de bandeja sin usar | No importado | No exportado | Se descartan. |

## Contenido multimedia y generadores

| Origen de Kdenlive | Importación | Exportación | Notas |
| --- | --- | --- | --- |
| Archivos de vídeo y audio | Compatible | Compatible | Conserva el flujo de vídeo/audio seleccionado (`vstream`/`astream`) y el estado desactivado del clip. |
| JPEG, PNG, WebP, BMP, TIFF, GIF, SVG y PDF | Compatible | Compatible | Importados como imágenes (primera página para PDF); exportados como productores `avformat` locales. |
| Imágenes por capas de Krita y PSD | Compatible | Compatible | Se importan las capas con escalado del vecino más cercano. |
| Velocidad constante, reproducción inversa y preservación del tono | Compatible | Compatible | Se transfiere mediante MLT `timewarp` (`warp_speed`, `warp_resource`, `warp_pitch`). Los fotogramas congelados se exportan con el filtro `freeze` de MLT. |
| Velocidad variable (reasignación de tiempo) | No importado | No exportado | Se omiten las rampas de velocidad; usa `.fcpxml` para rampas de velocidad. |
| Dimensiones de origen, selección de flujo y rotación del contenido multimedia | Compatible | Compatible | La selección de flujo se transfiere en ambas direcciones; la rotación EXIF/de contenedor se lee al importar. |
| Archivos proxy | Aproximado | No exportado | La importación siempre utiliza la ruta del archivo original e ignora los proxys. |
| Color sólido | Compatible | Compatible | Se transfiere mediante el productor `color` de MLT incluyendo el canal alfa. |
| Barras de color | Aproximado | Aproximado | Se asigna entre `frei0r.test_pat_B` y el Patrón de prueba de Shrimply. |
| Ruido blanco | Aproximado | Aproximado | Se asigna entre MLT `noise` y el generador de Ruido blanco de Shrimply. |
| Contador, incluido su pitido | Aproximado | No exportado | Se importa como texto animado más clips de onda senoidal de 1 kHz de un fotograma. |
| Clips de título (`kdenlivetitle`) | No importado | Aproximado | La exportación escribe los clips de texto de Shrimply como XML `kdenlivetitle` (`QGraphicsTextItem`) con fuente, tamaño, color, negrita/cursiva y alineación. |
| Secuencias de imágenes, presentaciones y marcadores de posición de medios faltantes | No importado | No exportado | Las rutas de medios faltantes se conservan para volver a vincularlas al importar. |

Los clips de barras de color, ruido blanco y contador en proyectos de Kdenlive
suelen almacenarse en archivos `.mlt` separados junto al proyecto; esos
archivos deben poder leerse durante la importación.

## Efectos de vídeo

Al importar, solo se importan los efectos activados en un clip de la línea de
tiempo (se omiten los efectos en el clip de la bandeja, la pista o la secuencia).

| Efecto de Kdenlive | Importación | Exportación | Notas |
| --- | --- | --- | --- |
| Transformar (`qtblend`) | Aproximado | Aproximado | La posición, escala, rotación, opacidad y fotogramas clave se transfieren en ambas direcciones (incluida la escala no uniforme). Las transformaciones apiladas se combinan al importar. |
| Modos de fusión (`qtblend`) | Compatible | Compatible | Normal, Añadir, Multiplicar, Trama, Superponer, Oscurecer, Aclarar, Sobreexponer color, Subexponer color, Luz fuerte, Luz suave, Diferencia y Exclusión se asignan de forma nativa. Los modos no reconocidos pasan a Normal. |
| Recortar (`qtcrop`) | Aproximado | Aproximado | El recorte rectangular animado se transfiere en ambas direcciones. El relleno redondeado, circular o con color se convierte en un rectángulo simple al importar. |
| Desenfoque gaussiano, de cuadro y direccional | Aproximado | Aproximado | `avfilter.gblur` conserva los planos RGB/Alfa/RGBA y fotogramas clave; `avfilter.dblur` conserva el radio y el ángulo; el desenfoque de cuadro se aproxima con desenfoque gaussiano al importar. |
| Croma y clave de luminancia | Aproximado | Aproximado | `chroma` (color clave, similitud) y `frei0r.lumakey` (umbral, suavidad, invertir) se transfieren con fotogramas clave. |
| Lift / gamma / ganancia y balance de blancos | Compatible | Compatible | `lift_gamma_gain` RGB por canal y la temperatura Kelvin de `frei0r.colgate` se asignan hacia y desde Gradación de color de Shrimply con fotogramas clave. |
| Saturación, cambio de tono, brillo, contraste y `avfilter.eq` | Compatible | Compatible | Se asignan hacia y desde Corrección de color con fotogramas clave (`avfilter.eq`, `frei0r.hueshift0r`, `brightness`). |
| LUT 3D (`avfilter.lut3d`) | Compatible | Compatible | Transfiere directamente la ruta del archivo LUT. |
| Invertir, espejo / voltear, pixelar, viñeta, enfocar, duotono, posterizar, umbral, resplandor, relieve, detección de bordes, caleidoscopio, distorsión de lente, aberración cromática, glitch, ruido / grano, tramado | Aproximado | Aproximado | Se asignan hacia y desde los efectos MLT/`frei0r`/`avfilter` correspondientes con parámetros animados donde sea compatible. |
| Fundido desde o hacia negro | Compatible | Compatible | Se asignan hacia y desde los fundidos de entrada y salida de clip (`fade_from_black`, `fade_to_black`). |
| Corrección de color selectiva, desenfoque radial/zoom, sombra paralela y otros efectos de vídeo | No importado | No exportado | Omitidos. |

## Máscaras de efecto

| Máscara de Kdenlive | Importación | Exportación | Notas |
| --- | --- | --- | --- |
| Formas alfa rectangulares y elípticas (`mask_start-frei0r.alphaspot`) | Aproximado | Aproximado | Transfiere posición, tamaño, rotación, calado, inversión y fotogramas clave para todos los modificadores de vídeo rasterizados compatibles enumerados arriba. |
| Otras formas de máscara, modos, grupos anidados o grupos con efectos no compatibles | No importado | No exportado | Omitidos. |

## Efectos de audio

| Función de audio de Kdenlive | Importación | Exportación | Notas |
| --- | --- | --- | --- |
| Fundido de entrada y salida de clip | Compatible | Compatible | Se asignan hacia y desde los fundidos de audio del clip (`fadein`, `fadeout`). |
| Ganancia constante y volumen animado | Compatible | Compatible | Se asignan hacia y desde el modificador de Ganancia en decibelios (`volume`) con fotogramas clave. |
| Volumen / ganancia de pista | Aproximado | Compatible | La ganancia constante de pista se asigna hacia y desde `<filter mlt_service="volume">` de la pista. |
| Panorama / balance, filtro paso bajo / paso alto, cambio de tono, EQ de 3 bandas, compresor, limitador, puerta de ruido, eco, coro, trémolo, normalización de sonoridad | Aproximado | Aproximado | Se asignan hacia y desde `panner`, `avfilter.lowpass`, `avfilter.highpass`, `rbpitch`, `ladspa.1197`, `avfilter.acompressor`, `avfilter.alimiter`, `avfilter.agate`, `avfilter.aecho`, `avfilter.chorus`, `avfilter.tremolo` y `loudness` con fotogramas clave. |
| Reverberación, distorsión y cualquier otro efecto de audio | No importado | No exportado | Omitidos. |

## Subtítulos

| Función de subtítulos de Kdenlive | Importación | Exportación | Notas |
| --- | --- | --- | --- |
| Subtítulos en la secuencia activa (ASS) | Aproximado | No exportado | Al importar, se transfieren la temporización, el texto, los saltos de línea y los espacios duros con estilo centrado en la parte inferior por defecto; las pistas ocultas permanecen desactivadas. Para exportar, guarda subtítulos ASS independientes mediante [Exportar](../export.md#captions-and-plain-text). |
| Subtítulos en secuencias anidadas y otros formatos de subtítulos | No importado | No exportado | Omitidos. |

## Cuándo se detiene la importación

La importación no escribe nada si la estructura del proyecto no es válida, o si un efecto
compatible o un archivo adjunto que necesita está malformado. Esto incluye un archivo
de proyecto dañado, una frecuencia de fotogramas o línea de tiempo faltantes, valores incorrectos en un efecto
compatible y un PDF, imagen por capas, archivo de subtítulos o archivo de generador
ilegible.
