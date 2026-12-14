# Códecs no libres

Las compilaciones para Linux, macOS y Windows pueden abrir clips locales RED R3D (`.r3d`) y
Blackmagic RAW (`.braw`) mediante un proceso de trabajo de códecs aislado y el
adaptador del fabricante correspondiente. El editor mantiene su ruta estándar de FFmpeg y se compila
sin los SDK de los fabricantes.

## RED R3D y Blackmagic RAW

| Formato | Disponibilidad | Configuración |
| --- | --- | --- |
| RED R3D (`.r3d`) | Flatpak de Linux x86-64, aplicación de macOS para Apple Silicon, ZIP de Windows x86-64 | Incluye el binario del proceso de trabajo. Abre **Configuración → Integraciones → Códecs no libres** para revisar el acuerdo de usuario final y descargar el adaptador y las bibliotecas de ejecución, y luego activa o desactiva la decodificación para clips nuevos. |
| Blackmagic RAW (`.braw`) y compilaciones personalizadas | Compilación desde el código fuente | Compila el proceso de trabajo y los adaptadores de los fabricantes con sus SDK y, a continuación, apunta `SHRIMPLY_BRAW_WORKER` o `SHRIMPLY_RED_WORKER` al ejecutable del proceso de trabajo. Consulta [vendor/nonfree-codec/README.md](https://github.com/soirihiroka/shrimply/tree/main/vendor/nonfree-codec) para conocer las marcas de compilación, versiones de SDK y detalles de empaquetado. |

## Transporte de fotogramas

Cada clip RAW abierto se ejecuta en su propio proceso de trabajo. Los fotogramas RGB48 decodificados en CPU se
transfieren a través de memoria compartida mediante muestras prestadas de iceoryx2 sin copias
adicionales. En Linux, con el adaptador CUDA opcional y un renderizador NVIDIA
compatible, los clips RED pueden descomprimirse y someterse a debayering directamente en la GPU mediante CUDA IPC
y transferirse a Vulkan.

Para consultar los términos de licencia de los SDK y entornos de ejecución de los fabricantes, véase
[Licencias](../../licenses.md#nonfree-sdk-and-codec-terms).
