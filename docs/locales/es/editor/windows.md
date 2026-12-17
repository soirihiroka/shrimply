# Windows

Las compilaciones de Windows cuentan con soporte de la comunidad.

## Requisitos

- **SO:** Windows 10 o posterior (x86-64).
- **GPU:** GPU NVIDIA (de Turing a Blackwell; GTX 900+ puede funcionar) con controladores NVIDIA actualizados.
- **Gestor de paquetes:** [WinGet](https://aka.ms/getwinget) (incluido con Instalador de aplicación de Windows).

## Instalar con WinGet

Ejecuta el script de configuración en PowerShell para registrar la fuente de
WinGet de Shrimply e instalar Shrimply Dev:

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

Aprueba la solicitud de administrador en la primera instalación con la misma
cuenta de Windows y luego abre una nueva terminal para usar `shrimply`.

Para actualizar a la última compilación:

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Tumbleweed --exact
```

### Archivo portátil

Como alternativa, descarga el archivo `.zip` de Windows desde
[GitHub Releases](https://github.com/soirihiroka/shrimply/releases), extráelo y
ejecuta `shrimply.exe`.
