# Importar

En escritorio, selecciona **Abrir proyecto**, elige un archivo de proyecto o
línea de tiempo de otro editor de vídeo y selecciona dónde guardar el proyecto
`.shrimp` convertido. Revisa las advertencias de conversión y comprueba la línea
de tiempo frente a la edición original antes de continuar.

## Formatos de proyecto y línea de tiempo compatibles

| Editor o formato | Archivos aceptados |
| --- | --- |
| [Adobe Premiere Pro](import/premiere.md) | `.prproj`, Final Cut Pro 7 XML (`.xml`) |
| [Final Cut Pro](import/final-cut-pro.md) | `.fcpxml`, `.fcpxmld` (`Info.fcpxml`), Final Cut Pro 7 XML (`.xml`) |
| [DaVinci Resolve](import/davinci-resolve.md) | `.drp`, `.drt`, `.otio`, `.fcpxml`, `.xml` |
| [VEGAS Pro](import/vegas.md) | `.veg` |
| [Kdenlive](import/kdenlive.md) | `.kdenlive` |
| [OpenTimelineIO](import/otio.md) | `.otio` |

Si tu selector de archivos abre un paquete `.fcpxmld` como una carpeta,
selecciona `Info.fcpxml` dentro de él.

## Gestión de medios al importar

Mantén los medios referenciados en las rutas registradas en la línea de tiempo
de origen (o en las mismas carpetas relativas al mover un proyecto entre
equipos). Al guardar el proyecto convertido, las fuentes MKV y WebM
referenciadas se remultiplexan sin pérdida a MP4 junto al nuevo archivo
`.shrimp`, compartiendo un mismo MP4 entre los clips que referencian la misma
fuente. Vuelve a vincular los archivos MKV o WebM faltantes en el editor
original antes de convertir; el resto de archivos sin conexión conservan sus
rutas guardadas para que puedas volver a vincularlos en Shrimply.

Para renderizar una línea de tiempo importada desde el terminal, ábrela y
guárdala primero como `.shrimp` en el editor; consulta la
[CLI](cli.md#render-a-project).
