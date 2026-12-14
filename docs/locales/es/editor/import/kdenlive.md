# Kdenlive

Al abrir un archivo `.kdenlive`, la línea de tiempo activa se convierte en un nuevo
proyecto de Shrimply. Se trata de una conversión unidireccional. La importación utiliza las rutas de los archivos multimedia originales
e ignora los archivos proxy. Consulta [Importar](../import.md#media-handling-on-import) para obtener información sobre el manejo de MKV y WebM.

Solo se convierten las filas marcadas como **Compatible** y **Aproximado** a continuación; todo
lo demás se omite.

## Proyecto y línea de tiempo

| Función de Kdenlive | Estado | Qué obtienes |
| --- | --- | --- |
| Frecuencia de fotogramas y tamaño del lienzo | Compatible | Se toman del perfil del proyecto. |
| Relación de aspecto de píxeles, modo de escaneo, metadatos de color, nombre del perfil y ajustes de audio | No importado | Shrimply mantiene sus propios valores predeterminados. |
| Nombre del proyecto | Aproximado | El nombre del archivo `.kdenlive`. Se ignora el título del proyecto de Kdenlive. |
| Orden de las pistas de vídeo y audio | Compatible | Se descartan las pistas negras y las pistas de vista previa de la línea de tiempo. |
| Estado de activación de la pista | Compatible | La configuración de ocultación de Kdenlive (audio, vídeo o ambos) se convierte en el estado activado/desactivado de la pista. |
| Nombres de pista, bloqueos, altura, plegado, asignación de destino y efectos de pista | No importado | Se descartan. |
| Huecos, posiciones de clips, recortes de entrada/salida y duraciones de origen | Compatible | Las posiciones, los huecos y los recortes siguen la frecuencia de fotogramas del proyecto. |
| Ambos carriles de una pista de Kdenlive | Aproximado | Cada carril no vacío se convierte en su propia pista. Se descartan las mezclas entre carriles. |
| Secuencias anidadas | Aproximado | Las secuencias usadas en la línea de tiempo se convierten en secuencias plegadas. Se omiten las secuencias de la bandeja sin usar y los subtítulos dentro de las secuencias anidadas. |
| Mezclas, fundidos cruzados, cortinillas y composiciones | No importado | Se descartan. |
| Marcadores de línea de tiempo y marcadores de clip | Aproximado | Se convierten en comentarios con su texto. Se mantiene la duración del rango. Los marcadores puntuales se convierten en comentarios de un fotograma. Los marcadores de clip siguen los recortes y la velocidad de esa copia, incluida la reproducción inversa. Los marcadores dentro de una secuencia anidada se muestran en la línea de tiempo activa. Los comentarios superpuestos pasan a pistas separadas. Un clip que es tanto de audio como de vídeo produce un solo comentario. Los colores de categoría usan la paleta de Shrimply. Los comentarios no se mueven si posteriormente editas el clip de origen. |
| Grupos de clips, zonas, notas, carpetas de bandeja, miniaturas y clips de bandeja sin usar | No importado | Se descartan. |
| Guías de vista previa y estado de la interfaz del editor | No importado | Se descartan. |

## Contenido multimedia y generadores

| Origen de Kdenlive | Estado | Qué obtienes |
| --- | --- | --- |
| Archivos de vídeo y audio | Compatible | Se importan con el flujo de vídeo o audio seleccionado. La reproducción sigue dependiendo de la compatibilidad multimedia de Shrimply. |
| JPEG, PNG, WebP, BMP, TIFF, GIF, SVG y PDF | Compatible | Se importan como imágenes. Un PDF usa su primera página. |
| Imágenes por capas de Krita y PSD | Compatible | Se importan las capas. El escalado utiliza el método del vecino más cercano. |
| Velocidad constante, reproducción inversa y preservación del tono | Compatible | Se transfieren la velocidad, la reproducción inversa y el bloqueo de tono, incluidos los recortes invertidos. |
| Velocidad variable (reasignación de tiempo) | No importado | Se omiten las rampas de velocidad. |
| Dimensiones de origen, selección de flujo y rotación del contenido multimedia | Compatible | Se importan cuando el archivo los registra. |
| Archivos proxy | Aproximado | Se utiliza el archivo original. Se ignora el proxy. |
| Color sólido | Compatible | Se importa como un fondo sólido, incluida la transparencia. |
| Barras de color | Aproximado | Se importan como el patrón de prueba estático de Shrimply. Los estilos de barras de Kdenlive no coinciden, por lo que se descarta el estilo elegido. |
| Ruido blanco | Aproximado | Se importa como vídeo y audio de ruido blanco de Shrimply. No se reproducen el patrón de ruido ni la imagen estéreo, y un inicio recortado puede quedar desfasado. |
| Contador, incluido su pitido | Aproximado | La dirección, el estilo de texto, el conteo de fotogramas descartados (drop-frame), los recortes y el fondo gris se convierten en texto animado. Los pitidos se convierten en clips separados de onda senoidal de 1 kHz de un fotograma. La tipografía puede diferir. Se omiten los anillos, la retícula y el barrido del fondo del reloj. |
| Otros generadores y listas de reproducción | No importado | Se dejan como rutas multimedia que Shrimply podría no reproducir. |
| Clips de título y plantillas de título | No importado | Se omiten. |
| Secuencias de imágenes y presentaciones | No importado | Se omite la temporización de la presentación. |
| Marcadores de posición de contenido multimedia faltante | No importado | Permanecen como faltantes. Shrimply conserva la ruta guardada. |

Los clips de barras de color, ruido blanco y contador suelen almacenarse en archivos
`.mlt` separados junto al proyecto. Esos archivos deben poder leerse durante
la importación. Tras la conversión, el elemento de Shrimply ya no necesita el archivo del generador.

## Efectos de vídeo

Solo se importan los efectos activados en un clip de la línea de tiempo. Los efectos en el clip de la bandeja,
en la pista o en la secuencia se omiten.

| Efecto de Kdenlive | Estado | Qué obtienes |
| --- | --- | --- |
| Transformar | Aproximado | Se transfieren la posición, la escala, la rotación, el anclaje, la opacidad y sus fotogramas clave, incluida la escala no uniforme. Las transformaciones apiladas se combinan. El sesgo y el recorte en medio de una pila pueden quedar desajustados. |
| Modos de fusión Normal y Trama | Compatible | Los demás modos de fusión pasan a Normal. |
| Recortar | Aproximado | Se transfiere un recorte rectangular animado. El relleno redondeado, circular o con color se convierte en un rectángulo simple. Un recorte después de una rotación puede seguir el origen sin rotar. |
| Desenfoque gaussiano | Aproximado | Se conserva el desenfoque de solo color o solo alfa. Cualquier otra selección de canales desenfoca toda la imagen. |
| Croma | Aproximado | Se transfieren el color clave y la varianza (asignada a la similitud de Shrimply, incluida la animación). Un color clave animado se convierte en un solo color. Los demás ajustes del croma usan los valores predeterminados de Shrimply. |
| Saturación | Compatible | Se importa como corrección de color, incluida la animación. |
| Cambio de tono | Compatible | Se importa como corrección de color, incluida la animación. |
| Lift / gamma / ganancia | Aproximado | El canal rojo se convierte en brillo, gamma y valor. Se descartan las diferencias entre canales. |
| Fundido desde o hacia negro | Compatible | Se importa como fundido de entrada o salida del clip. |
| Corrección de color selectiva | No importado | Se descarta. |
| Todos los demás efectos de vídeo | No importado | Se descartan. |

## Máscaras de efecto

| Máscara de Kdenlive | Estado | Qué obtienes |
| --- | --- | --- |
| Formas alfa rectangulares y elípticas | Aproximado | Cubre Recortar, Desenfoque gaussiano, Croma, Saturación, Cambio de tono y Lift / gamma / ganancia. La máscara se aplica a cada modificador del grupo. |
| Otras formas de máscara, modos, grupos anidados o grupos con otros efectos | No importado | Se omiten la máscara y los efectos agrupados. |

## Efectos de audio

| Función de audio de Kdenlive | Estado | Qué obtienes |
| --- | --- | --- |
| Fundido de entrada y salida de clip | Compatible | Se importa como fundidos de audio. |
| Ganancia constante | Compatible | Se importa como un modificador de ganancia en decibelios. |
| Volumen animado | Compatible | Los fotogramas clave de nivel se convierten en un modificador de ganancia. |
| Todos los demás efectos de audio | No importado | Se descartan. |
| Efectos de audio de pista y mezcla | No importado | Se omiten. Solo se importan los efectos del clip. |

## Subtítulos

| Función de subtítulos de Kdenlive | Estado | Qué obtienes |
| --- | --- | --- |
| Subtítulos en la secuencia activa (ASS) | Aproximado | Se transfieren la temporización, el texto, los saltos de línea y los espacios duros. |
| Subtítulos ocultos | Compatible | Una pista de subtítulos oculta permanece desactivada. |
| Fuentes, contornos, posición y otros estilos | Aproximado | Se reemplazan por un único subtítulo centrado en la parte inferior. |
| Subtítulos en secuencias anidadas y otros formatos de subtítulos | No importado | Se omiten. |

## Cuándo se detiene la importación

La importación no escribe nada si la estructura del proyecto no es válida, o si un efecto
compatible o un archivo adjunto que necesita está malformado. Esto incluye un archivo
de proyecto dañado, una frecuencia de fotogramas o línea de tiempo faltantes, valores incorrectos en un efecto
compatible y un PDF, imagen por capas, archivo de subtítulos o archivo de generador
ilegible.

Los archivos de origen MKV y WebM faltantes detienen la importación. Otros archivos multimedia faltantes pueden permanecer
sin conexión durante la importación y aparecerán como faltantes durante la reproducción.
