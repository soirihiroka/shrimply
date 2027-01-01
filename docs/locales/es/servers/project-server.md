# Servidor de proyectos

Aloja proyectos compartidos de Shrimply, historial de revisiones, medios
sincronizados y sesiones de captura en vivo en un equipo local o remoto (puerto
predeterminado `27486`).

## Ejecutar con Docker Compose

Crea `project-server.env` con credenciales (esta cuenta tiene acceso a todos los
proyectos del servidor):

```dotenv
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

Guarda `compose.yaml` junto a `project-server.env` e inicia el contenedor con
`docker compose up -d`:

```docker-compose
services:
  shrimply-project-server:
    image: ghcr.io/soirihiroka/shrimply-project:tumbleweed
    restart: unless-stopped
    env_file:
      - project-server.env
    ports:
      - "127.0.0.1:27486:27486"
    volumes:
      - shrimply-projects:/data

volumes:
  shrimply-projects:
```

Esto escucha en `127.0.0.1:27486` para acceso local o mediante proxy inverso.
Para acceso directo en red local (LAN) con descubrimiento automático DNS-SD,
reemplaza `ports` por `network_mode: host` y define
`SHRIMPLY_PROJECT_SERVER_NAME` para que Docker no anuncie el ID del contenedor.

## Conectar Shrimply

1. Abre **Configuración → Servidores → Servidores de proyectos**, añade la URL
   del servidor (como `http://127.0.0.1:27486`) e inicia sesión, o ejecuta
   `shrimply project login` desde la [CLI](../editor/cli.md). Los nombres de
   host sin esquema prueban primero HTTPS y luego HTTP en el puerto `27486`.
2. Selecciona el servidor en **Ubicación** al crear un proyecto nuevo, o abre un
   proyecto compartido existente desde el lanzador.

Detrás de un proxy inverso, termina HTTPS y reenvía `GET /v1`,
`/shrimply.project.v4.ProjectSignIn/*` y
`/shrimply.project.v4.ProjectService/*` sobre HTTP/2 en texto plano, eliminando
cualquier prefijo de ruta de la URL.

## Proyectos compartidos e historial de versiones

Las bases de datos de escritorio y los proyectos compartidos usan el mismo grafo de historial. Abre **Ajustes del proyecto → Historial** en el editor o **Propiedades → Historial** en el lanzador. El grafo muestra todas las ramas, con la revisión más reciente primero. Cada punto es una revisión. Sigue una línea de color hacia abajo para ver dónde comenzó una rama. **HEAD** marca la rama abierta y una estrella marca la rama predeterminada.

Selecciona una revisión para ver su descripción y los cambios respecto a su padre debajo del grafo. Cada propiedad editada muestra juntos el valor anterior y el nuevo, por ejemplo **Anchura del lienzo** 1920 → 1080. Selecciona una rama o un punto de control en la barra lateral para saltar a él. Haz clic derecho en una fila o abre el menú **⋮** para trabajar con esa revisión. **Comparar desde aquí** usa la revisión seleccionada como punto de partida hasta que detengas la comparación.

Usa las flechas para expandir o contraer ediciones. Un punto de bifurcación permanece visible incluso cuando su grupo está contraído. El grafo muestra las ediciones heredadas una sola vez, en la rama donde se realizaron.

- **Vista previa** abre una copia de solo lectura en una ventana independiente de escritorio.
- **Cambiar a esta versión** abre una copia editable de cualquier revisión. El primer cambio que guardes crea una rama en esa revisión. Cerrar sin editar no deja ninguna rama nueva.
- Selecciona una revisión para abrir su rama, renombrarla o **Establecer como predeterminado**. Cambiar la rama predeterminada afecta a futuras aperturas. Los editores que ya trabajan en una rama permanecen en ella.
- **Crear punto de control…** asigna a una revisión un título y una descripción opcional. Un punto de control agrupa todas las ediciones desde el punto de control anterior, incluido el trabajo de los colaboradores. Las ediciones posteriores forman un grupo en el extremo de la rama. Expande cualquier grupo para comparar, cambiar a una revisión o crear un punto de control en una edición individual. La expansión es local a tu vista.
- Un punto de control aparece en todas las ramas que incluyan su revisión. Por ejemplo, añadir un punto de control en la revisión 20 entre los puntos de control de las revisiones 10 y 30 divide el grupo en 11–20 y 21–30 en un historial lineal. Eliminarlo vuelve a unir los grupos. Todas las revisiones siguen disponibles.

Los colaboradores en una misma rama mantienen cabezales de reproducción y selecciones independientes. Shrimply aplica automáticamente las ediciones compatibles a la última revisión. Si las ediciones simultáneas entran en conflicto, **Guardar como nueva rama** conserva tu borrador en una rama separada y la abre. **Recargar rama** pide confirmación antes de reemplazar tu borrador con la versión compartida. La edición activa requiere conexión con el servidor. Cada revisión tiene como máximo un padre. No existe fusión entre ramas.

- **Guardar como…** guarda la revisión compartida actual como un nuevo proyecto `.shrimplydb` local o como una instantánea `.shrimp`. El historial del servidor permanece en el servidor. Conserva la carpeta `.media` adyacente junto al archivo guardado.
- Las escenas de [Blender](../editor/integrations/blender.md) y [Manim](../editor/integrations/manim.md) solo son compatibles con proyectos locales de escritorio: ejecutan herramientas locales externas y dependen de importaciones locales o recursos externos que no están incluidos en el servidor. Renderízalas a archivos multimedia antes de añadirlas a un proyecto compartido.
- **Configuración → Caché → Borrar** elimina los medios descargados localmente y los recursos remotos de Ebi fijados sin afectar al almacenamiento del servidor.

### Historial de versiones en la CLI

Actualiza Shrimply y el servidor de proyectos juntos. Dirígete a un proyecto compartido en la CLI con `SERVER_URL#PROJECT_UUID` para seguir su rama predeterminada actual.

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history branches
shrimply --project "$shared_project" project history list --grouped
shrimply --project "$shared_project" project history checkout --revision 8
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history checkpoint --revision 12 --name 'Review cut' --description 'Trimmed the opening scene'
shrimply --project "$shared_project" --dry-run project history remove-checkpoint --revision 12
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

Usa el `target` devuelto por `checkout` o `branches` como el siguiente argumento de `--project` para permanecer en esa rama. Cada checkout crea un nuevo destino. Reutiliza el mismo destino para seguir editándolo. Usa `project history rename-branch --branch UUID --name NAME` y `project history make-default --branch UUID` con el ID de rama obtenido de `branches`. Omite `--grouped` para listar todas las ediciones.

Omite `--dry-run` en `restore` para publicar la revisión restaurada como un nuevo extremo (`--expected-head` cancela la operación si entretanto han llegado ediciones más recientes).

### Archivos de texto incrustados del proyecto

Los proyectos pueden incrustar scripts y datos de texto en rutas que distinguen
entre mayúsculas y minúsculas:

```sh
shrimply --project "$shared_project" project files write --path scenes/title.ebi --text 'wait(2s)'
shrimply --project "$shared_project" ebi check-file --path scenes/title.ebi
shrimply --project "$shared_project" ebi insert --path scenes/title.ebi --frame 0
shrimply --project "$shared_project" project files read --path scenes/title.ebi
```

Los scripts de Ebi incrustados resuelven importaciones relativas dentro del
árbol de archivos del proyecto, y los recursos HTTP remotos obtenidos por un
script de Ebi compartido quedan fijados en el servidor para todos los
colaboradores.

## Almacenamiento, configuración y actualizaciones

El contenedor almacena `/data/projects.sqlite` junto con `/data/projects.sqlite.blobs/`. Para montar mediante enlace directorios del host en lugar de un volumen con nombre, hazlos escribibles por el UID/GID `10001` (por ejemplo, `sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`) y móntalos en `/data`. Detén el servidor antes de hacer copias de seguridad o mover ambas rutas juntas.

Actualiza el editor y el servidor juntos para el protocolo de proyectos 7. Haz una copia de seguridad de ambas rutas antes del primer inicio. La actualización coloca las revisiones existentes en **Main**, conserva sus ID y convierte los nombres de versión existentes en puntos de control. Para revertir, restaura juntos la base de datos y los blobs previos a la actualización.

### Variables de entorno y CLI

```text
shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH
```

`LISTEN_ADDRESS` usa por defecto `0.0.0.0:27486`; `DATABASE_PATH` usa por
defecto `/data/projects.sqlite` en Docker (`--version` y `--build-info` muestran
metadatos de versión y salen).

| Variable | Obligatoria | Valor predeterminado | Descripción |
| --- | --- | --- | --- |
| `SHRIMPLY_PROJECT_SERVER_USERNAME` | Sí | Ninguno | Nombre de usuario para iniciar sesión (no vacío, sin `:`). |
| `SHRIMPLY_PROJECT_SERVER_PASSWORD` | Sí | Ninguno | Contraseña para iniciar sesión (no vacía). |
| `SHRIMPLY_PROJECT_SERVER_NAME` | No | Nombre del host | Nombre visible para el catálogo y el descubrimiento LAN (máx. 80 caracteres). |
| `SHRIMPLY_PROJECT_SERVER_DISCOVERY` | No | Activado (no loopback) | Establece `0` para desactivar DNS-SD en LAN (`_shrimply._tcp.local.`). |
| `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET` | No | Desactivado | Ruta del socket Unix de `packaging/project-server-maintenance.py` para reinicio/actualización remotos. |
| `SHRIMPLY_BUILD_GIT_HASH` | No | Ninguno | SHA de commit de 40 caracteres requerido para verificar el mantenimiento remoto. |

### Reinicio y actualización remotos

En un host Linux con Docker Compose, ejecuta el gestor de mantenimiento junto a
Compose:

```console
$ mkdir -p ./project-server-maintenance
$ python3 packaging/project-server-maintenance.py --compose-file ./compose.yaml \
    --socket ./project-server-maintenance/manager.sock --pull
```

Monta `./project-server-maintenance:/maintenance` dentro del contenedor (monta
el directorio, no el archivo del socket directamente), define
`SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock` y reenvía
`/shrimply.project.maintenance.v1.ProjectMaintenance/*` si utilizas un proxy
inverso.

| Opción | Valor predeterminado | Descripción |
| --- | --- | --- |
| `--compose-file` | Obligatoria | Ruta a `compose.yaml`. |
| `--socket` | Obligatoria | Ruta en el host para el socket Unix. |
| `--service` | `shrimply-project-server` | Nombre del servicio de Compose. |
| `--server-uid` | `10001` | UID del host autorizado para conectarse al socket. |
| `--pull` | Desactivado | Consulta el registro cada 5 min en busca de actualizaciones (de lo contrario revisa la imagen local cada 15 s para reinicios). |
