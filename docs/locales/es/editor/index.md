# Espacio de trabajo

Crea un proyecto, establece las dimensiones del lienzo y la frecuencia de
fotogramas, y trabaja en cuatro paneles: el Inspector a la izquierda, la Vista
previa en el centro, los Ámbitos (Scopes) a la derecha y la Línea de tiempo en
la parte inferior.

![Espacio de trabajo de Shrimply con el menú de la línea de tiempo a la izquierda de la regla de tiempo y el monitor de audio a la derecha](../img/editor-workspace-scopes.svg)

## Controles de la barra superior

- Alterna el Inspector izquierdo (<kbd>Ctrl+1</kbd> / <kbd>⌘1</kbd>), la Línea
  de tiempo inferior (<kbd>Ctrl+2</kbd> / <kbd>⌘2</kbd>) y el panel derecho de
  Ámbitos desde los tres botones de panel en la barra superior.
- Haz clic en el nombre del proyecto para renombrarlo, en el icono de controles
  deslizantes para abrir los Ajustes del proyecto (Ajustes, Información e
  Historial), en **Exportar** (<kbd>Ctrl+E</kbd> / <kbd>⌘E</kbd>) para
  renderizar, o en el icono de menú para abrir **Ajustes** de la aplicación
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

Ámbitos (Scopes) es el panel de análisis derecho, separado del Inspector. Al
enfocar un clip, Ámbitos cambia automáticamente a la vista predeterminada para
ese tipo de clip, y el menú superior te permite elegir otro modo en cualquier
momento:

| Clip enfocado | Modo predeterminado | Modos disponibles en el desplegable |
| --- | --- | --- |
| Clip de vídeo o sin selección | Forma de onda | Forma de onda y Desfile RGB (ámbitos de color en GPU en vivo del fotograma compuesto). |
| Clip de audio | Espectrograma | Espectrograma, Espectro de frecuencias, Forma de onda estéreo (Izquierda y Derecha), Forma de onda y Desfile RGB. |
| Clip de Ebi | Árbol de elementos de Ebi | Árbol de elementos en vivo arriba y propiedades calculadas de estilo/diseño abajo, con un botón selector de elementos en el lienzo (además de Forma de onda y Desfile RGB). |

### Medidor de nivel de audio en vivo

Haz clic derecho en el encabezado a la izquierda de la regla de tiempo para
abrir el menú de la línea de tiempo. Activa **Mostrar monitor de audio** para
ver los niveles pico estéreo en dB en el borde derecho de la línea de tiempo.
