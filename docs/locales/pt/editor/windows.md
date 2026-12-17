# Windows

As compilações para Windows contam com suporte da comunidade.

## Requisitos

- **Sistema operacional:** Windows 10 ou posterior (x86-64).
- **GPU:** GPU NVIDIA (Turing até Blackwell; GTX 900+ pode funcionar) com drivers NVIDIA atualizados.
- **Gerenciador de pacotes:** [WinGet](https://aka.ms/getwinget) (incluído com o Instalador de Aplicativo do Windows).

## Instalar com WinGet

Execute o script de configuração no PowerShell para registrar a fonte WinGet do
Shrimply e instalar o Shrimply Dev:

```powershell
irm https://shrimply.pages.dev/install.ps1 | iex
```

Aprove o aviso de administrador na primeira instalação com a mesma conta do
Windows e abra um novo terminal para usar `shrimply`.

Para atualizar para a compilação mais recente:

```powershell
winget upgrade --source shrimply --id Soirihiroka.Shrimply.Tumbleweed --exact
```

### Arquivo portátil

Como alternativa, baixe o arquivo `.zip` para Windows no
[GitHub Releases](https://github.com/soirihiroka/shrimply/releases), extraia-o e
execute `shrimply.exe`.
