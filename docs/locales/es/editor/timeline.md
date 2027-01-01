# Línea de tiempo

## Pistas

| Pista | Contiene |
| --- | --- |
| Vídeo | Metraje, imágenes, texto, formas, dibujos de Pintura, escenas 3D y clips procedurales. Las pistas superiores se dibujan sobre las inferiores. |
| Audio | Música, diálogos, grabaciones y voz generada. |
| Subtítulos | Subtítulos cronometrados que puedes renderizar en vídeo o [exportar por separado](export.md#captions-and-plain-text). |
| Comentarios | Notas codificadas por color en la línea de tiempo que se excluyen de la vista previa y de la exportación. |

Haz clic en <img class="action-icon" src="../../../external/adwaita-icon-theme/Adwaita/symbolic/actions/value-increase-symbolic.svg" alt="Añadir"> **Añadir**
en la cabecera de una pista (o arrastra archivos desde el gestor de archivos o la Bandeja de medios) para colocar
medios en el cabezal de reproducción. Cuando hay varias pistas del mismo tipo seleccionadas, el
archivo se añade a cada una de ellas. Los elementos recién creados se detienen antes del siguiente clip en
esa pista.

Para convertir subtítulos en texto editable, selecciona uno o más subtítulos, haz clic derecho en uno de ellos y elige **Convertir en clips de texto**. Cada subtítulo seleccionado se mueve a una nueva pista de vídeo correspondiente a su pista de origen y conserva sus tiempos de inicio y fin. Los subtítulos no seleccionados permanecen en su sitio.

Para reemplazar toda una pista de subtítulos, haz clic derecho en su encabezado y elige **Convertir en pista de vídeo**. El texto convertido aparece en el vídeo y deja de incluirse en las exportaciones de subtítulos. Deshacer restaura los subtítulos originales.

## Barra de herramientas y modos de colisión al arrastrar

La barra vertical en el borde izquierdo de la línea de tiempo controla el ajuste magnético,
las herramientas del puntero y lo que ocurre cuando un clip arrastrado se superpone a clips existentes:

| Grupo | Herramienta | Atajo | Comportamiento |
| --- | --- | --- | --- |
| Ajuste magnético | Imán | <kbd>N</kbd> | Ajusta movimientos, recortes y cortes al cabezal de reproducción, a los bordes de clips, a los ciclos de repetición y a los [pulsos detectados](#beat-detection). |
| Cursor | Puntero | <kbd>V</kbd> | Selecciona, arrastra y recorta clips (<kbd>Alt+X</kbd> alterna entre Puntero y Corte). |
| Cursor | Corte | <kbd>C</kbd> | Haz clic en un clip para dividirlo en ese fotograma. |
| Modo de arrastre | Sobrescribir / Insertar | <kbd>Alt+O</kbd> | Recorta o divide los clips subyacentes donde sueltes un clip. |
| Modo de arrastre | Bloquear | <kbd>Alt+B</kbd> | Detiene los clips arrastrados contra los clips vecinos en la misma pista. |
| Modo de arrastre | Nueva pista | <kbd>Alt+N</kbd> | Coloca los clips que colisionan en una pista nueva en lugar de sobrescribir. |

## Edición, grupos y secuencias plegadas

- Arrastra el borde izquierdo o derecho de un clip para recortarlo, pulsa <kbd>S</kbd> para dividir todas
  las pistas en el cabezal de reproducción (<kbd>Ctrl+K</kbd> / <kbd>⌘K</kbd> divide solo los clips
  seleccionados), o pulsa <kbd>Q</kbd> y <kbd>W</kbd> para recortar en rizo el inicio o el final del clip
  hasta el cabezal de reproducción.
- Selecciona clips (o haz clic en un espacio vacío de una pista) y pulsa <kbd>D</kbd> o
  <kbd>Delete</kbd> para eliminar; usa <kbd>Shift+D</kbd> o <kbd>Shift+Delete</kbd>
  para eliminar en rizo y cerrar el hueco. En escritorio, haz clic derecho en un clip de audio y
  elige **Eliminar silencios** para cortar los intervalos silenciosos automáticamente.
- Pulsa <kbd>Ctrl+G</kbd> / <kbd>⌘G</kbd> para agrupar clips de modo que se muevan juntos
  (<kbd>Ctrl+Shift+G</kbd> / <kbd>⌘⇧G</kbd> desagrupa).
- Haz clic derecho en los clips seleccionados y elige **Plegar secuencia** para anidarlos en línea en
  la línea de tiempo. Dentro de una secuencia plegada expandida, haz clic derecho para añadir pistas arriba
  o abajo, sacar clips de nuevo hacia fuera o elegir **Desvincular carpeta** para separar
  una copia independiente.

## Detección de pulsos

Shrimply puede analizar clips rítmicos y musicales para dibujar líneas de compás y de pulso a lo largo de
la línea de tiempo para editar al ritmo de la música.

![Cuadrícula de detección de pulsos que muestra líneas de compás verdes continuas con puntos cada cuatro pulsos y líneas de pulso verdes discontinuas](../img/editor-beat-grid.svg)


### Activar el ajuste a pulsos

El ajuste a pulsos combina el análisis por clip con el ajuste magnético de la línea de tiempo:

1. Selecciona un clip de audio respaldado por archivo y activa **Detección de pulsos** en la
   pestaña Efecto del inspector (o haz clic derecho en el clip de audio en la línea de tiempo y
   elige **Activar detección de pulsos**).
2. Activa el Imán (<kbd>N</kbd>) en la barra de herramientas.
3. Haz clic derecho en la cabecera a la izquierda de la regla de tiempo para abrir el menú de la Línea de tiempo.
   Comprueba que **Mostrar pulsos** esté activado (es la opción predeterminada).

### Leer y borrar marcadores de pulso

- Cada cuarto pulso (un compás) dibuja una línea verde continua a través de las pistas con un punto verde
  en el clip de audio; los pulsos intermedios dibujan líneas verdes discontinuas. Al alejar el zoom,
  se ocultan primero las líneas de pulso y luego las líneas de compás en niveles de zoom muy amplios.
- Los marcadores siguen automáticamente la [velocidad de reproducción](effects.md#built-in-clip-cards) del clip
  (incluida la reproducción inversa) y el modo de repetición, ajustándose a la cuadrícula de fotogramas
  del proyecto.
- Los clips sin un pulso constante indican *No se detectó un pulso fiable*. Los marcadores de pulso
  son automáticos y no se pueden arrastrar manualmente; desactiva **Detección de pulsos** en
  el clip para borrarlos.

## Grabación y captura en vivo

- Mueve el cabezal de reproducción al tiempo de inicio y haz clic en el icono Grabar en el encabezado de una pista de vídeo o de audio. La reproducción continúa durante la captura y se detiene automáticamente antes del siguiente clip en esa pista.
- Haz clic derecho en el icono Grabar de una pista para elegir entre entradas de micrófono, **Grabación de pantalla** (escritorio) o entradas de cámara (web).
- Elige **Añadir → Añadir clip… → Vídeo en directo** o **Micrófono en directo** para colocar una ranura de captura reutilizable en la línea de tiempo y controlar la grabación desde el Inspector.
- En Android, selecciona un clip de **Vídeo en directo** y elige una cámara en **Entrada en directo**. Pulsa **Habilitar cámara** para un proyecto local o **Compartir cámara con el proyecto** para un proyecto compartido. Permite el acceso a la cámara y pulsa **Grabar clip**. La captura es solo de vídeo. Salir del editor detiene la cámara.

## Atajos de teclado y preajustes

Pulsa <kbd>Ctrl+?</kbd> / <kbd>⌘?</kbd> (o elige **Atajos** en el
menú del proyecto) para buscar y personalizar asignaciones en los nueve ámbitos, o
importar y exportar archivos `shrimply-shortcuts.toml`. El selector de preajustes incluye
Shrimply (predeterminado), Premiere Pro, DaVinci Resolve, Final Cut Pro, Kdenlive,
VEGAS Pro, CapCut, Windows y Bog.

| Atajo predeterminado | Acción |
| --- | --- |
| <kbd>Space</kbd>, <kbd>K</kbd>, <kbd>L</kbd> | Reproducir/Pausar, Pausar y Reproducir hacia adelante (pulsa <kbd>L</kbd> de nuevo para aumentar la velocidad) |
| <kbd>Left</kbd> / <kbd>Right</kbd> (<kbd>Shift</kbd> para ±5) | Avanzar o retroceder 1 fotograma (o 5 fotogramas) |
| <kbd>Up</kbd> / <kbd>Down</kbd> | Saltar al punto de edición anterior o siguiente |
| <kbd>S</kbd> / <kbd>Ctrl+K</kbd> (<kbd>⌘K</kbd>) | Dividir todas las pistas / dividir los clips seleccionados en el cabezal de reproducción |
| <kbd>Q</kbd> / <kbd>W</kbd> | Recortar en rizo el inicio o el final del clip hasta el cabezal de reproducción |
| <kbd>D</kbd> / <kbd>Shift+D</kbd> | Eliminar selección o hueco / eliminar en rizo la selección |
| <kbd>Ctrl+D</kbd> (<kbd>⌘D</kbd>) / <kbd>Ctrl+R</kbd> (<kbd>⌘R</kbd>) | Duplicar selección / cambiar velocidad del clip |
| <kbd>Ctrl+Shift+V</kbd> (<kbd>⌘⇧V</kbd>) | Reemplazar propiedades en los clips seleccionados |
| <kbd>Z</kbd> / <kbd>F11</kbd> (<kbd>⌘⌃F</kbd>) | Alternar zoom de la línea de tiempo / vista previa a pantalla completa |
