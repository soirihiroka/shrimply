# Windows

Las compilaciones de Windows cuentan con soporte de la comunidad.

## Requisitos

- **SO:** Windows 10 o posterior (x86-64).
- **GPU:** GPU NVIDIA (de Turing a Blackwell; GTX 900+ puede funcionar) con controladores NVIDIA actualizados.
- **Gestor de paquetes:** [WinGet](https://aka.ms/getwinget) (incluido con Instalador de aplicación de Windows).

## Instalar con WinGet

Ejecuta el script de instalación en PowerShell para registrar el origen WinGet de Shrimply e instalar Shrimply Tumbleweed (compilaciones continuas desde `main`):

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

Para instalar Shrimply Dev (compilaciones de desarrollo activo desde `dev`) junto con Tumbleweed (expone `shrimply-dev`):

```powershell
irm https://shrimply.pages.dev/install-dev.ps1 | iex
```

Aprueba el aviso de administrador en la primera instalación con la misma cuenta de Windows y luego abre una nueva terminal para usar `shrimply` (o `shrimply-dev`).

Para actualizar a las últimas compilaciones:

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Tumbleweed --exact
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Dev --exact
```

### Archivo portátil

Como alternativa, descarga el archivo `.zip` de Windows (`shrimply-windows-x86_64.zip` para Tumbleweed o `shrimply-dev-windows-x86_64.zip` para Dev) desde [GitHub Releases](https://github.com/soirihiroka/shrimply/releases), extráelo y ejecuta `shrimply.exe` para Tumbleweed o `shrimply-dev.exe` para Dev.
