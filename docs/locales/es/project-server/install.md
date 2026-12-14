# Instalación del servidor de proyectos

## Ejecutar con Docker

Crea `project-server.env` con las credenciales (esta cuenta accede a todos los proyectos del servidor):

```dotenv
SHRIMPLY_PROJECT_SERVER_USERNAME=editor
SHRIMPLY_PROJECT_SERVER_PASSWORD=replace-with-a-strong-password
```

Guarda `compose.yaml` junto a `project-server.env` e inícialo con `docker compose up -d`:

```docker-compose
services:
  shrimply-project-server:
    image: ghcr.io/soirihiroka/shrimply-project:dev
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

Esto se vincula a `127.0.0.1:27486` para uso local o mediante un proxy inverso. Para acceso directo por LAN con descubrimiento DNS-SD, sustituye `ports` por `network_mode: host` y define `SHRIMPLY_PROJECT_SERVER_NAME` para que Docker no informe el ID del contenedor.

## Almacenamiento

El servidor almacena `/data/projects.sqlite` (metadatos y texto incrustado) junto con `/data/projects.sqlite.blobs/` (contenido multimedia direccionado por contenido, derivado al añadir `.blobs` a la ruta de la base de datos).

Para montar mediante enlace directorios del host en lugar de un volumen con nombre, hazlos escribibles por el UID/GID `10001` del contenedor (p. ej., `sudo install -d -o 10001 -g 10001 /srv/shrimply-projects`) y móntalos en `/data` (y opcionalmente un segundo disco en `/data/projects.sqlite.blobs`). Detén el servidor antes de hacer copias de seguridad o mover ambas rutas juntas.

## Configuración

### Variables de entorno

| Variable | Obligatoria | Valor predeterminado | Descripción |
| --- | --- | --- | --- |
| `SHRIMPLY_PROJECT_SERVER_USERNAME` | Sí | — | Nombre de usuario para iniciar sesión (no vacío, sin `:`). |
| `SHRIMPLY_PROJECT_SERVER_PASSWORD` | Sí | — | Contraseña para iniciar sesión (no vacía). |
| `SHRIMPLY_PROJECT_SERVER_NAME` | No | Nombre de host | Nombre visible para `GET /v1`, el catálogo y el descubrimiento LAN (máx. 80 caracteres). |
| `SHRIMPLY_PROJECT_SERVER_DISCOVERY` | No | Activado (fuera de loopback) | Establécelo en `0` para desactivar DNS-SD en LAN (`_shrimply._tcp.local.`). |
| `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET` | No | Desactivado | Ruta del socket Unix de `packaging/project-server-maintenance.py` para reinicio/actualización remotos. |
| `SHRIMPLY_BUILD_GIT_HASH` | No | — | SHA de commit de 40 caracteres informado por `GET /v1` y `--build-info` (obligatorio para mantenimiento remoto). |

### Argumentos de la CLI

```text
shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH
```

- `LISTEN_ADDRESS` toma `0.0.0.0:27486` de forma predeterminada.
- `DATABASE_PATH` toma `/data/projects.sqlite` de forma predeterminada en Docker.
- `--version` y `--build-info` imprimen los metadatos de versión/protocolo y finalizan.

## Conectar desde Shrimply

1. Añade la URL del servidor (p. ej., `http://127.0.0.1:27486`) en **Configuración → Servidores → Servidores de proyectos** e inicia sesión (o usa `shrimply project login`). Los nombres de host sin esquema intentan primero HTTPS y luego HTTP en el puerto `27486`.
2. [Crea o abre un proyecto compartido](index.md#shared-projects) desde el lanzador.

Detrás de un proxy inverso, termina HTTPS y reenvía `GET /v1`, `/shrimply.project.v4.ProjectSignIn/*` y `/shrimply.project.v4.ProjectService/*` sobre HTTP/2 en texto claro (eliminando cualquier prefijo de ruta de la URL).

## Reinicio y actualización remotos

En un host Linux con Docker Compose, ejecuta el gestor de mantenimiento:

```console
$ mkdir -p ./project-server-maintenance
$ python3 packaging/project-server-maintenance.py --compose-file ./compose.yaml \
    --socket ./project-server-maintenance/manager.sock --pull
```

Monta mediante enlace `./project-server-maintenance:/maintenance` en el contenedor (no el archivo de socket en sí), establece `SHRIMPLY_PROJECT_SERVER_MAINTENANCE_SOCKET=/maintenance/manager.sock` y reenvía `/shrimply.project.maintenance.v1.ProjectMaintenance/*` si usas un proxy inverso.

| Opción | Valor predeterminado | Descripción |
| --- | --- | --- |
| `--compose-file` | Obligatoria | Ruta a `compose.yaml`. |
| `--socket` | Obligatoria | Ruta en el host para el socket Unix. |
| `--service` | `shrimply-project-server` | Nombre del servicio de Compose. |
| `--server-uid` | `10001` | UID del host autorizado para conectarse al socket. |
| `--pull` | Desactivado | Consulta el registro cada 5 min en busca de actualizaciones (de lo contrario, comprueba la imagen local cada 15 s para reinicios). |
