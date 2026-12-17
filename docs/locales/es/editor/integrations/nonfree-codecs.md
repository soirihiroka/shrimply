# Códecs no libres

Las compilaciones de escritorio en Linux, macOS y Windows pueden decodificar
material local RED R3D (`.r3d`) y Blackmagic RAW (`.braw`) mediante un proceso
de trabajo aislado sin incluir SDK propietarios de fabricantes en el binario
principal del editor.

## Configuración por formato

| Formato | Disponibilidad | Configuración |
| --- | --- | --- |
| RED R3D (`.r3d`) | Flatpak de Linux x86-64, aplicación de macOS para Apple Silicon, compilación para Windows x86-64 | Abre **Ajustes → Integraciones → Códecs no libres**, revisa el acuerdo de licencia del fabricante, descarga el adaptador y las bibliotecas de ejecución, y activa la decodificación para clips nuevos. |
| Blackmagic RAW (`.braw`) y compilaciones personalizadas | Compilación desde el código fuente | Compila el proceso de trabajo y los adaptadores de los fabricantes con sus SDK y, a continuación, apunta `SHRIMPLY_BRAW_WORKER` o `SHRIMPLY_RED_WORKER` al ejecutable del proceso de trabajo. Consulta [vendor/nonfree-codec/README.md](https://github.com/soirihiroka/shrimply/tree/main/vendor/nonfree-codec) para conocer las versiones de SDK y las marcas de compilación. |

Para consultar los términos de licencia de los SDK y entornos de ejecución de
los fabricantes, véase [Licencias](../../licenses.md#nonfree-sdk-and-codec-terms).
