# CLI

En escritorio, selecciona **Instalar** en **Configuración → Integraciones → Línea de comandos** para añadir `shrimply` y `ebi` a tu `PATH` (vuelve a abrir el terminal después). El enlace `ebi` ejecuta la [CLI de Ebi](../ebi/cli.md) mediante el mismo ejecutable.

## Buscar un comando

```console
$ shrimply --help
$ shrimply cli search "trim a clip"
$ shrimply clips trim --help
$ shrimply schema clips trim
```

Usa `--project PATH` para seleccionar un proyecto y `--dry-run` para previsualizar las ediciones compatibles.

## Proyectos y sesiones activas

```console
$ shrimply project list --server http://localhost:27486 --query "Demo"
$ shrimply project sessions list
```

Ambos comandos devuelven un `target` que puedes pasar a `--project` o establecer mediante `SHRIMPLY_PROJECT` (una ruta `.shrimplydb` local o `SERVER_URL#PROJECT_UUID`). Establece `SHRIMPLY_CLIP` con un UUID de clip obtenido de `clips list` para evitar repetir el destino del clip. Las marcas explícitas anulan los valores predeterminados del entorno.

```console
$ export SHRIMPLY_PROJECT='http://localhost:27486#PROJECT_UUID'
$ export SHRIMPLY_CLIP='CLIP_UUID'
$ shrimply clips get
```

Para un nuevo proyecto de escritorio, elige una ruta de base de datos sin usar. Abre una instantánea `.shrimp` existente para importar una copia nueva. Omite `--destination` para usar un nombre de archivo sin usar junto a la instantánea.

```console
$ shrimply --project demo.shrimplydb project create --name Demo
$ shrimply --project demo.shrimplydb project export --destination demo.shrimp
$ shrimply --project demo.shrimp project open --destination review.shrimplydb
$ shrimply --project review.shrimplydb project history list --grouped
$ shrimply --project review.shrimplydb project history checkout --revision 0
```

Usa el `target` devuelto como el siguiente argumento de `--project` para editar esa revisión extraída. Una ruta de base de datos sin especificar rama sigue la rama predeterminada. Los proyectos locales y compartidos usan los mismos [comandos de historial](../servers/project-server.md#cli-version-history).

## Renderizar un proyecto

Renderiza un proyecto `.shrimplydb` sin abrir el editor (si existe una sesión activa, el renderizado usa su instantánea actual):

```console
$ shrimply render --project project.shrimplydb -o video.mp4
$ shrimply render --help
```

Importa primero las [líneas de tiempo externas](interchange.md) y guárdalas como `.shrimplydb` en el editor. Los orígenes de Blender y Manim ya deben estar aprobados en **Configuración → Orígenes de confianza**.

## Evaluar el rendimiento de la reproducción

- `shrimply player performance --project project.shrimplydb` lee los tiempos continuos promedio/P95/P99 (en nanosegundos) de una sesión abierta del editor.
- `shrimply player benchmark --project project.shrimplydb --frames 120` mide únicamente el worker de vista previa. Informa del rendimiento, las latencias y el perfilado por etapa. Añade `--replays 1` para una primera reproducción y una repetición a la velocidad de fotogramas del proyecto antes de las pasadas de rendimiento. Usa `--preview-extent '[1280,720]'` para establecer los límites de vista previa del worker.
- `shrimply player benchmark --project project.shrimplydb --editor --frames 120 --replays 1` abre una ventana independiente del editor, reproduce dos veces los primeros 120 fotogramas, luego cierra la ventana e informa del resultado. El editor usa su tamaño real de vista previa.

Ambos modos de prueba de rendimiento leen el proyecto guardado. Usa `--dry-run` para validar la solicitud sin iniciar la reproducción y `--if-revision REVISION` para exigir una revisión de contenido específica.

Mantén visible la ventana de prueba de rendimiento y no cambies el transporte ni el tamaño de la ventana. El modo editor requiere una base de datos local o un proyecto compartido. El editor reproduce con sus ajustes habituales de audio, línea de tiempo y vista previa. Una ejecución informa de los límites de vista previa solicitados en píxeles y de las dimensiones de textura de cada imagen presentada. El renderizado de vista previa sin límites tiene una extensión nula.

Cada entrada en `presentations` corresponde a un fotograma programado del proyecto. Registra los tiempos de solicitud, finalización del worker y presentación en ventana relativos al inicio de la reproducción. Presentación significa que el editor envió el búfer de ventana al compositor. Esto no mide el barrido físico de la pantalla.

- `latency_ns` mide desde el límite del fotograma programado en el reloj de reproducción hasta la presentación, con la duración real de la solicitud como límite inferior.
- `missed_frames` incluye los fotogramas tardíos, omitidos y no presentados. `max_consecutive_misses` indica la racha más larga.
- `p95_ns` clasifica toda la pasada. Una presentación ausente se clasifica después de todas las latencias medidas. Si eso sitúa el percentil 95 entre los fotogramas ausentes, el resultado es nulo.
- `p95_delivery_interval_ns` mide los intervalos entre imágenes presentadas sucesivas. Las filas de tiempos en `profile` cubren únicamente las muestras más recientes.
