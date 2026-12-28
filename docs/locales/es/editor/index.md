# Espacio de trabajo

Crea un proyecto, establece las dimensiones del lienzo y la frecuencia de
fotogramas, y trabaja en cuatro paneles: el Inspector a la izquierda, la Vista
previa en el centro, los Ámbitos (Scopes) a la derecha y la Línea de tiempo en
la parte inferior.

![Espacio de trabajo de Shrimply con el menú de la línea de tiempo a la izquierda de la regla de tiempo y el monitor de audio a la derecha](../img/editor-workspace-scopes.svg)

En escritorio, elige un nuevo archivo `.shrimplydb` para cada proyecto. Esta base de datos almacena la línea de tiempo, los archivos del proyecto, las referencias de medios, las ediciones, las ramas y los puntos de control. Conserva los medios originales. Cierra todas las sesiones antes de copiar la base de datos para que las escrituras pendientes en su diario hayan llegado al archivo del proyecto.

Abre **Ajustes del proyecto → Historial** para ver el [grafo de ramas](../servers/project-server.md#shared-projects-and-version-history). **Cambiar a esta versión** comienza en cualquier revisión. La primera edición crea una rama. **Establecer como predeterminado** cambia qué rama se abre la próxima vez. Elige **Crear punto de control…** en cualquier revisión para agrupar las ediciones desde el punto de control anterior. Añadir un punto de control anterior divide el grupo automáticamente. Las **Etiquetas** del proyecto organizan los proyectos en el lanzador.

Usa **Guardar como…** para elegir un formato. Un nuevo `.shrimplydb` abre una copia con todas las ramas locales, revisiones y puntos de control. Elige un nombre de archivo nuevo y mantén disponibles los medios originales. Una instantánea `.shrimp` contiene solo la revisión actual y te mantiene en la rama abierta. Abrir una instantánea importa una base de datos nueva y deja intacto el archivo original.

## Controles de la barra superior

- Alterna el Inspector izquierdo (<kbd>Ctrl+1</kbd> / <kbd>⌘1</kbd>), la Línea
  de tiempo inferior (<kbd>Ctrl+2</kbd> / <kbd>⌘2</kbd>) y el panel derecho de
  Ámbitos desde los tres botones de panel en la barra superior.
- Haz clic en el nombre del proyecto para renombrarlo, en el icono de controles
  deslizantes para abrir los Ajustes del proyecto (Ajustes, Información e
  Historial), en **Exportar** (<kbd>Ctrl+E</kbd> / <kbd>⌘E</kbd>) para
  renderizar, o en el icono de menú para abrir **Configuración** de la aplicación
  (<kbd>Ctrl+,</kbd> / <kbd>⌘,</kbd>) y **Atajos** (<kbd>Ctrl+?</kbd> /
  <kbd>⌘?</kbd>).

## Inspector, Bandeja de medios y Origen

El panel izquierdo cambia sus pestañas según tu selección actual:

| Selección | Pestañas mostradas | Propósito |
| --- | --- | --- |
| Nada seleccionado | Bandeja de medios | Busca archivos del proyecto, haz clic en **+** (Importar archivo… o Nuevo archivo de Ebi), arrastra recursos a las pistas y gestiona la sincronización con el [Servidor de proyectos](../servers/project-server.md). |
| Clip de vídeo o audio | Efecto, Origen | Ajusta la reproducción, las transformaciones y los [modificadores](effects.md) en Efecto, o recorre el medio de origen sin recortar con su propio reloj en Origen sin mover el cabezal de reproducción de la línea de tiempo. Haz clic en Información (ⓘ) para ver detalles de los flujos. |
| [Clip de Ebi](media.md#ebi-clips) | Efecto, Origen (Origen / Vista previa) | Efecto muestra las entradas de [`reflect(...)`](../ebi/variables.md#reflected-inputs) y las conexiones de Señales; Origen alterna entre el editor de código Ebi integrado y una vista previa aislada de la escena. |
| [Clip de subtítulos](media.md#captions) | Texto, Efecto, Origen | Edita el texto y la dirección de escritura en Texto, o activa las anulaciones de Diseño y Apariencia en Efecto. |
| [Transición](transitions.md) | Efecto, Origen | Elige el tipo de transición y la curva en Efecto, o reproduce una demostración A/B en Origen. |
| Pista o Comentario | Pista / Inspeccionar, o Comentario | Activa o desactiva pistas, establece el idioma de la pista de subtítulos o edita las notas de la línea de tiempo. |

## Barra de herramientas de vista previa

A lo largo del borde izquierdo del lienzo de Vista previa:

- Haz clic en el número de FPS en vivo para abrir el inspector de rendimiento
  (tiempos de fotograma, Limpiar y Copiar JSON).
- Alterna las guías de área segura y alineación (usa la rueda para hacer zoom en
  el lienzo, arrastra con el botón central para desplazar y haz clic central
  para ajustar a la pantalla).
- Cuando un [Servidor de inferencia](../servers/compute-server.md) proporciona
  OCR, pausa la reproducción y haz clic en Selección de texto para resaltar y
  copiar texto directamente desde el fotograma de vídeo renderizado.
- Al seleccionar un [clip de pintura](effects.md#paint-clips-and-tools), se
  añaden las herramientas de dibujo vectorial y papel cebolla a la misma barra.

## Ámbitos y monitor de audio

El panel **Ámbitos** se sitúa a la derecha del reproductor. Elige una pestaña en la parte superior o abre **…** para ver las pestañas que no caben. Arrastra el divisor del panel para hacer espacio para más pestañas. Al seleccionar un clip se abre su vista predeterminada, a menos que Consola esté activa.

| Clip enfocado | Pestaña predeterminada | Otras pestañas de análisis |
| --- | --- | --- |
| Clip de vídeo o sin selección | Forma de onda | Desfile RGB |
| Clip de audio | Espectrograma | Espectro de frecuencia, Forma de onda estéreo, Forma de onda, Desfile RGB |
| Clip de Ebi | Elementos | Forma de onda, Desfile RGB |

En los clips de Ebi, selecciona un elemento en el árbol o usa el botón del puntero para elegirlo en la vista previa. El panel inferior muestra las propiedades del elemento seleccionado.

**Consola** muestra los mensajes de registro recientes del editor en ejecución. Desplázate hacia arriba para pausar el desplazamiento automático y vuelve al final para seguir los mensajes nuevos. **Copiar** copia el historial mostrado. **Borrar** borra ese historial.

### Medidor de nivel de audio en vivo

Haz clic derecho en el encabezado a la izquierda de la regla de tiempo para
abrir el menú de la línea de tiempo. Activa **Mostrar monitor de audio** para
ver los niveles pico estéreo en dB en el borde derecho de la línea de tiempo.
