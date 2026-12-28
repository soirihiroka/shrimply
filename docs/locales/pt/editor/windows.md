# Windows

As compilações para Windows contam com suporte da comunidade.

## Requisitos

- **Sistema operacional:** Windows 10 ou posterior (x86-64).
- **GPU:** GPU NVIDIA (Turing até Blackwell; GTX 900+ pode funcionar) com drivers NVIDIA atualizados.
- **Gerenciador de pacotes:** [WinGet](https://aka.ms/getwinget) (incluído com o Instalador de Aplicativo do Windows).

## Instalar com WinGet

Execute o script de configuração no PowerShell para registrar a fonte WinGet do Shrimply e instalar o Shrimply Tumbleweed (compilações contínuas de `main`):

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

Para instalar o Shrimply Dev (compilações de desenvolvimento ativo de `dev`) junto com o Tumbleweed (expõe `shrimply-dev`):

```powershell
irm https://shrimply.pages.dev/install-dev.ps1 | iex
```

Aprove a solicitação de administrador na primeira instalação com a mesma conta do Windows e, em seguida, abra um novo terminal para usar `shrimply` (ou `shrimply-dev`).

Para atualizar para as compilações mais recentes:

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Tumbleweed --exact
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Dev --exact
```

### Arquivo portátil

Como alternativa, baixe o arquivo `.zip` do Windows (`shrimply-windows-x86_64.zip` para Tumbleweed ou `shrimply-dev-windows-x86_64.zip` para Dev) em [GitHub Releases](https://github.com/soirihiroka/shrimply/releases), extraia-o e execute `shrimply.exe` para Tumbleweed ou `shrimply-dev.exe` para Dev.
