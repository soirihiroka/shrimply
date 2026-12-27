# Intercambio de líneas de tiempo

Shrimply importa archivos de proyecto y de línea de tiempo de otros editores de
vídeo y vuelve a exportar líneas de tiempo editables sin decodificar ni
recodificar tus archivos multimedia.

- **Importar**: En escritorio, selecciona **Abrir proyecto**, elige un archivo de
  proyecto o línea de tiempo de otro editor y elige dónde guardar el proyecto
  `.shrimplydb` convertido. Revisa las advertencias de conversión y comprueba la
  línea de tiempo frente a la edición original antes de continuar.
- **Exportar**: Haz clic en **Exportar** (<kbd>Ctrl+E</kbd> / <kbd>⌘E</kbd>) y
  elige un formato de línea de tiempo en **Exportar → Tipo de archivo** para
  seguir editando en otra aplicación. Para archivos renderizados de vídeo, audio
  o subtítulos, consulta [Exportar](export.md).

## Editores y formatos compatibles

Abre cualquier página de editor o formato para ver tablas detalladas de
importación y exportación, reglas de conversión exactas y salvedades.

| Editor o formato | Importación | Exportación |
| --- | --- | --- |
| [Adobe Premiere Pro](interchange/premiere.md) | `.prproj`, FCP7 XML (`.xml`) | FCP7 XML (`.xml`) |
| [Final Cut Pro](interchange/final-cut-pro.md) | `.fcpxml`, `.fcpxmld` (`Info.fcpxml`), FCP7 XML (`.xml`) | `.fcpxml`, FCP7 XML (`.xml`) |
| [DaVinci Resolve](interchange/davinci-resolve.md) | `.drp`, `.drt`, `.otio`, `.fcpxml`, `.xml` | `.otio`, `.fcpxml`, `.xml`, `.edl` |
| [Kdenlive](interchange/kdenlive.md) | `.kdenlive` | `.kdenlive`, `.otio` |
| [VEGAS Pro](interchange/vegas.md) | `.veg` | Ninguna |
| [OpenTimelineIO](interchange/otio.md) | `.otio` | `.otio` |
| [CMX 3600 EDL](interchange/edl.md) | Ninguna | `.edl` |

Si tu selector de archivos abre un paquete `.fcpxmld` como una carpeta,
selecciona `Info.fcpxml` dentro de él.

## Matriz de funciones de importación

| Función | Premiere (`.prproj`) | FCP7 XML (`.xml`) | Final Cut Pro (`.fcpxml`) | Resolve (`.drp` / `.drt`) | VEGAS (`.veg`) | Kdenlive (`.kdenlive`) | OTIO (`.otio`) |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Pistas, cortes, huecos, recortes | Compatible | Compatible | Compatible | Compatible | Compatible | Compatible | Compatible |
| Activación de pistas y clips | Compatible | Compatible | Compatible | Aproximado | Compatible | Compatible | Compatible |
| Flujos multimedia alternativos | No importado | Compatible | Compatible | Compatible | Aproximado | Compatible | Aproximado |
| Velocidad, inversión, congelación | Aproximado | Aproximado | Aproximado | No importado | Aproximado | Compatible | Aproximado |
| Transiciones de corte y fundidos | Aproximado | Aproximado | Aproximado | Aproximado | Aproximado | Aproximado | Aproximado |
| Transformación y recorte (con fotogramas clave) | No importado | Aproximado | Aproximado | No importado | No importado | Aproximado | No importado |
| Opacidad y modos de fusión | No importado | Compatible | Compatible | No importado | Aproximado | Compatible | Aproximado |
| Efectos visuales y color | No importado | Aproximado | Aproximado | No importado | No importado | Aproximado | No importado |
| Ganancia, panorama y efectos de audio | No importado | Aproximado | Aproximado | No importado | Aproximado | Aproximado | Aproximado |
| Títulos y generadores | No importado | Aproximado | Aproximado | No importado | No importado | Aproximado | Aproximado |
| Subtítulos | No importado | No importado | Aproximado | Aproximado | No importado | Aproximado | No importado |
| Secuencias anidadas / plegadas | No importado | Aproximado | Aproximado | Aproximado | No importado | Aproximado | Aproximado |
| Marcadores y comentarios | No importado | Aproximado | Aproximado | No importado | Aproximado | Aproximado | Aproximado |

## Matriz de funciones de exportación

| Función | FCP7 XML (`.xml`) | Final Cut Pro (`.fcpxml`) | Kdenlive (`.kdenlive`) | OpenTimelineIO (`.otio`) | CMX 3600 EDL (`.edl`) |
| --- | --- | --- | --- | --- | --- |
| Pistas, cortes, huecos y recortes | Compatible | Compatible | Compatible | Compatible | Solo una pista de vídeo |
| Activación de pistas y clips | Compatible | Compatible | Compatible | Compatible | Solo clips activados |
| Flujos multimedia alternativos | Compatible | Compatible | Compatible | Aproximado | No exportado |
| Velocidad, inversión, congelación | Compatible | Compatible | Compatible | Compatible | Velocidad hacia adelante (`M2`) |
| Rampas de velocidad variable | No exportado | Aproximado | No exportado | No exportado | No exportado |
| Transiciones de corte y fundidos | Aproximado | Aproximado | Solo fundidos de borde | Aproximado | Disolvencias (`D`) |
| Transformación y recorte (con fotogramas clave) | Aproximado | Aproximado | Aproximado | No exportado | No exportado |
| Opacidad y modos de fusión | Compatible | Compatible | Compatible | Aproximado | No exportado |
| Efectos visuales y color | Aproximado | Aproximado | Aproximado | No exportado | No exportado |
| Ganancia, panorama y efectos de audio | Aproximado | Aproximado | Aproximado | Aproximado | No exportado |
| Títulos y generadores | Aproximado | Aproximado | Aproximado | Aproximado | No exportado |
| Subtítulos | No exportado | Aproximado | No exportado | No exportado | No exportado |
| Secuencias anidadas / plegadas | Aproximado | Aproximado | Aproximado | Aproximado | No exportado |
| Marcadores y comentarios | Aproximado | Aproximado | Aproximado | Aproximado | Aproximado (`* LOC:`) |
| Límites de frecuencia de fotogramas | Entera o NTSC | Cualquier tasa racional | Cualquier tasa racional | Cualquier tasa racional | 23,976, 24, 25, 29,97, 30 fps |

<span id="media-handling-on-import"></span>

## Gestión de medios

- **Al importar**: Mantén los medios referenciados en las rutas registradas en
  la línea de tiempo de origen (o en las mismas carpetas relativas al mover un
  proyecto entre equipos). Al guardar el proyecto convertido se copian los
  flujos de cada archivo MKV o WebM referenciado sin recodificarlos. Shrimply
  utiliza MP4 cuando puede conservar todas las pistas y MKV para VP8 u otros
  flujos que requieren Matroska. Los clips que comparten un origen utilizan una
  sola copia junto al nuevo archivo `.shrimplydb`. Puedes volver a vincular los
  medios que falten en Shrimply.
- **Al exportar**: Las líneas de tiempo exportadas enlazan directamente con los
  archivos multimedia locales originales, así que envía los archivos de origen
  junto con la línea de tiempo exportada y vuelve a vincularlos si los mueves.
  Los medios vinculados/incrustados deben volver a vincularse a archivos locales
  antes de exportar una línea de tiempo.

Para renderizar una línea de tiempo importada desde el terminal, ábrela y
guárdala primero como `.shrimplydb` en el editor; consulta la
[CLI](cli.md#render-a-project).
