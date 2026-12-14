# Windows

Actualmente Windows cuenta con soporte de la comunidad.

## Requisitos

* **SO**: Windows 10 o posterior (x86_64).
* **GPU**: una GPU NVIDIA compatible (de Turing a Blackwell; GTX 900+ puede
  funcionar) con controladores NVIDIA actualizados.

## Instalación

### WinGet

Ejecuta esto en PowerShell con [WinGet](https://aka.ms/getwinget) instalado.

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

En el primer uso, aprueba la solicitud de administrador con la misma cuenta de Windows.
El [script de configuración](https://shrimply.pages.dev/install.ps1)
comprueba el SHA-256 del certificado del catálogo antes de confiar en él en este equipo
y registrar la fuente de Shrimply. A continuación, WinGet instala Shrimply Dev para
tu cuenta. Abre una nueva terminal para ejecutar `shrimply`.

Para actualizar Shrimply Dev, ejecuta

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Dev --exact
```

### ZIP portátil

Descarga el ZIP de Windows desde [GitHub Releases](https://github.com/soirihiroka/shrimply/releases),
extráelo y ejecuta `shrimply.exe`.
