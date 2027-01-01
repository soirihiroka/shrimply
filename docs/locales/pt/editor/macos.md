# macOS

## Requisitos

- **SO:** macOS 15 ou posterior.
- **Hardware:** Mac com Apple Silicon ou Intel com Metal e VideoToolbox.

## Instalar em um Mac com Intel

Baixe o arquivo `macos-x86_64.zip` do seu canal em [Releases](https://github.com/soirihiroka/shrimply/releases), descompacte-o e mova o aplicativo para Aplicativos. Essas compilações usam assinatura ad-hoc. Os downloads opcionais de RED e Blackmagic RAW estão disponíveis apenas para Apple Silicon no macOS.

## Instalar com Homebrew (Apple Silicon)

Instale o Shrimply Tumbleweed (compilações contínuas de `main`):

```console
$ brew install --cask soirihiroka/tap/shrimply
```

Para instalar o Shrimply Dev (compilações de desenvolvimento ativo de `dev`) junto com o Tumbleweed como `Shrimply Dev.app`:

```console
$ brew install --cask soirihiroka/tap/shrimply-dev
```

Para atualizar para as compilações mais recentes:

```console
$ brew upgrade --cask soirihiroka/tap/shrimply
$ brew upgrade --cask soirihiroka/tap/shrimply-dev
```

## Notas da plataforma

- Ambos os casks removem os atributos de quarentena do macOS automaticamente na instalação e na atualização (o Shrimply usa assinatura ad-hoc).
- O Shrimply usa o estilo de janela Liquid Glass por padrão no macOS; altere o estilo em **Configurações → Aparência**.
