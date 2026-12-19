# macOS

## Requisitos

- **Sistema operacional:** macOS 15 ou posterior.
- **Hardware:** Mac com Apple Silicon ou Intel.

## Instalar em um Mac com Intel

Baixe o arquivo `macos-x86_64.zip` na página de [versões](https://github.com/soirihiroka/shrimply/releases), descompacte-o e mova o app para Aplicativos.

## Instalar com Homebrew (Apple Silicon)

Instale o cask do Shrimply:

```console
$ brew install --cask soirihiroka/tap/shrimply
```

Para atualizar para a compilação mais recente:

```console
$ brew upgrade --cask soirihiroka/tap/shrimply
```

## Notas da plataforma

- O cask remove os atributos de quarentena do macOS automaticamente na
  instalação e na atualização (o Shrimply possui assinatura ad-hoc).
- O Shrimply usa o estilo de janela Liquid Glass por padrão no macOS; altere os
  estilos em **Configurações → Aparência**.
