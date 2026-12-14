# Cómo funciona

`shrimply-project-server` aloja proyectos compartidos de Shrimply, historial de revisiones, contenido multimedia direccionado por contenido y sesiones de captura en directo mediante gRPC sobre HTTP/2 (protocolo 6, puerto predeterminado `27486`).

- **`GET /v1`** informa la versión del protocolo, la versión de compilación, la revisión de Git y el nombre del servidor para realizar comprobaciones de compatibilidad antes de iniciar sesión.
- **Descubrimiento LAN** anuncia `_shrimply._tcp.local.` mediante DNS-SD en direcciones que no son loopback, salvo que `SHRIMPLY_PROJECT_SERVER_DISCOVERY=0`.
- **Almacenamiento** guarda metadatos, revisiones y archivos de texto incrustados en una base de datos SQLite, y archivos multimedia binarios deduplicados en `<database>.blobs/<sha256>` (cargas fragmentadas reanudables, lecturas por rango de bytes, picos de forma de onda compartidos). **Vaciar caché** elimina el contenido multimedia descargado localmente y los recursos de Ebi.

## Proyectos compartidos

Selecciona tu [servidor de proyectos](install.md) en **Ubicación** al crear un proyecto, o abre un proyecto compartido existente desde el lanzador. Los colaboradores mantienen cabezales de reproducción y selecciones independientes; las ediciones que no se solapan se fusionan sobre la revisión más reciente, mientras que las ediciones activas requieren conexión con el servidor.

Usa **Guardar como** para exportar un archivo `.shrimp` local y la carpeta `.media` adyacente (mueve ambos juntos). Renderiza las fuentes de Blender y Manim a contenido multimedia antes de importarlas a un proyecto compartido. El servidor también retransmite transmisiones compartidas de captura en directo y grabaciones remotas entre los equipos conectados bajo demanda.

## Historial de versiones

Cada edición publicada crea una revisión. Actualiza Shrimply y el servidor de proyectos juntos. Dirígete a un proyecto compartido en la CLI con `SERVER_URL#PROJECT_UUID`:

```sh
shared_project='https://project-server.example#00000000-0000-4000-8000-000000000001'
shrimply --project "$shared_project" project history list
shrimply --project "$shared_project" project history diff --from 8 --to 12
shrimply --project "$shared_project" project history name --revision 12 --name 'Review cut'
shrimply --project "$shared_project" --dry-run project history restore --revision 8 --expected-head 12
```

Omite `--dry-run` para publicar la revisión restaurada como una nueva cabecera (`--expected-head` rechaza la restauración si llegaron ediciones más recientes).

## Archivos de texto del proyecto

Los proyectos pueden incrustar scripts y datos de texto bajo rutas que distinguen entre mayúsculas y minúsculas (hasta 512 archivos, 256 KiB cada uno, 2 MiB en total). Las comprobaciones de resumen criptográfico evitan que las escrituras obsoletas sobrescriban ediciones simultáneas:

```sh
shrimply --project "$shared_project" project files write --path scenes/title.ebi --text 'wait(2s)'
shrimply --project "$shared_project" ebi check-file --path scenes/title.ebi
shrimply --project "$shared_project" ebi insert --path scenes/title.ebi --frame 0
shrimply --project "$shared_project" project files read --path scenes/title.ebi
```

Los scripts de Ebi incrustados resuelven las importaciones relativas dentro del árbol de archivos del proyecto; los recursos HTTP remotos obtenidos por un script de Ebi compartido quedan fijados en el servidor para todos los colaboradores.
