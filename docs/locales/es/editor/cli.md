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

Ambos comandos devuelven un `target` que puedes pasar a `--project` o establecer mediante `SHRIMPLY_PROJECT` (una ruta `.shrimp` local o `SERVER_URL#PROJECT_UUID`). Establece `SHRIMPLY_CLIP` con un UUID de clip de `clips list` para evitar repetir el destino del clip. Las opciones explícitas anulan los valores predeterminados del entorno.

```console
$ export SHRIMPLY_PROJECT='http://localhost:27486#PROJECT_UUID'
$ export SHRIMPLY_CLIP='CLIP_UUID'
$ shrimply clips get
```

## Renderizar un proyecto

Renderiza un proyecto `.shrimp` sin abrir el editor (si existe una sesión activa, el renderizado usa su instantánea actual):

```console
$ shrimply render --project project.shrimp -o video.mp4
$ shrimply render --help
```

Primero importa [líneas de tiempo externas](interchange.md) y guárdalas como `.shrimp` en el editor. Las fuentes de Blender y Manim ya deben estar aprobadas en **Configuración → Fuentes de confianza**.

## Evaluar el rendimiento de la reproducción

- `shrimply player performance --project project.shrimp` lee los tiempos medios móviles/P95/P99 (en nanosegundos) de una sesión abierta del editor.
- `shrimply player benchmark --project project.shrimp --frames 120` ejecuta pasadas sin interfaz gráfica en frío y en caliente en el trabajador de vista previa nativo e informa del rendimiento, las latencias y el perfilado por etapa.
