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

Los colaboradores mantienen cursores de reproducción y selecciones
independientes. Las ediciones que no se solapan se fusionan automáticamente
sobre la última revisión; la edición activa requiere conexión con el servidor.

- Usa **Guardar como** para exportar un archivo `.shrimp` independiente junto
  con su carpeta `.media` adyacente (mueve ambos juntos).
- Renderiza las escenas de [Blender](../editor/integrations/blender.md) y
  [Manim](../editor/integrations/manim.md) a archivos multimedia antes de
  añadirlas a un proyecto compartido.
- **Configuración → Caché → Vaciar** elimina los medios descargados localmente y
  los recursos remotos de Ebi fijados sin afectar al almacenamiento del servidor.

### Historial de versiones en la CLI

Actualiza Shrimply y el servidor de proyectos a la vez. Especifica un proyecto
compartido en la CLI con `SERVER_URL#PROJECT_UUID`:

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history list
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history name --revision 12 --name 'Review cut'
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

Omite `--dry-run` para publicar la revisión restaurada como nueva cabecera
(`--expected-head` cancela la operación si entretanto se guardaron ediciones más
recientes).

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

El contenedor almacena `/data/projects.sqlite` junto a
`/data/projects.sqlite.blobs/`. Para montar directorios del host en lugar de un
volumen con nombre, hazlos escribibles por UID/GID `10001` (por ejemplo,
`sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`) y móntalos en
`/data`. Detén el servidor antes de hacer copias de seguridad o mover ambas
rutas juntas.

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
