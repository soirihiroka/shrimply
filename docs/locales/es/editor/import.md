# Importar

En escritorio, selecciona **Abrir proyecto** y elige un archivo de proyecto o
línea de tiempo; luego elige dónde guardar el proyecto `.shrimp` convertido.
Revisa las advertencias de importación y compara la edición convertida con la
original antes de continuar.

## Formatos de proyecto compatibles

| Editor o formato | Archivos |
| --- | --- |
| [Kdenlive](import/kdenlive.md) | `.kdenlive` |
| [OpenTimelineIO](import/otio.md) | `.otio` |
| [Adobe Premiere Pro](import/premiere.md) | `.prproj`, Final Cut Pro 7 XML (`.xml`) |
| [Final Cut Pro](import/final-cut-pro.md) | `.fcpxml`, `.fcpxmld` (`Info.fcpxml`), Final Cut Pro 7 XML (`.xml`) |
| [DaVinci Resolve](import/davinci-resolve.md) | `.drp`, `.drt`, `.otio`, `.fcpxml`, `.xml` |
| Sony / MAGIX VEGAS Pro | `.veg` |

Si el selector de archivos muestra un paquete `.fcpxmld` como una carpeta, abre
`Info.fcpxml` dentro de él.

## Gestión de medios al importar

Mantén disponibles los medios referenciados en las rutas de la línea de tiempo de
origen. Al guardar el proyecto importado, los medios MKV y WebM remultiplexados
se escriben como MP4 junto al nuevo archivo `.shrimp`. Los clips que comparten un
origen comparten un mismo MP4. Vuelve a vincular los archivos MKV o WebM faltantes
antes de importar. Los demás archivos faltantes permanecen vinculados para
volver a vincularlos en Shrimply.

Para renderizar una línea de tiempo importada desde el terminal, ábrela y
guárdala primero como `.shrimp` en el editor. Consulta la
[CLI](cli.md#render-a-project).

## VEGAS Pro

Abre el archivo `.veg` original y conserva las rutas relativas de los medios. Shrimply importa pistas, cortes, recortes y grupos. Los marcadores se convierten en comentarios. Revisa la velocidad y los fundidos. Antes de importar, renderiza los títulos, generadores, proyectos anidados y efectos que quieras conservar.
