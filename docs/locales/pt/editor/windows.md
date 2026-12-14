# Windows

O Windows atualmente conta com suporte da comunidade.

## Requisitos

* **Sistema operacional**: Windows 10 ou posterior (x86_64).
* **GPU**: uma GPU NVIDIA compatível (Turing até Blackwell; GTX 900+ pode
  funcionar) com drivers NVIDIA atualizados.

## Instalação

### WinGet

Execute isto no PowerShell com o [WinGet](https://aka.ms/getwinget) instalado.

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

No primeiro uso, aprove o aviso de administrador com a mesma conta do Windows.
O [script de configuração](https://shrimply.pages.dev/install.ps1)
verifica o SHA-256 do certificado do catálogo antes de confiar nele neste computador
e registrar a fonte do Shrimply. Em seguida, o WinGet instala o Shrimply Dev para
a sua conta. Abra um novo terminal para executar `shrimply`.

Para atualizar o Shrimply Dev, execute

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Dev --exact
```

### ZIP portátil

Baixe o ZIP do Windows no [GitHub Releases](https://github.com/soirihiroka/shrimply/releases),
extraia-o e execute `shrimply.exe`.
