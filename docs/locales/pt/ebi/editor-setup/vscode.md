# VS Code

A extensão do VS Code (`editor/crates/ebi/editors/vscode`) fornece realce de sintaxe para `.ebi` e conecta-se a `shrimply ebi lsp`. A extensão fica desabilitada em workspaces não confiáveis.

## Instalação

Compile e instale o VSIX localmente:

```console
$ cd editor/crates/ebi/editors/vscode
$ npm ci && npm run package
$ code --install-extension ebi-0.1.0.vsix
```

Instale a [CLI do Shrimply](../../editor/cli.md) ou coloque o executável autônomo `ebi-lsp` no `PATH`; veja [Servidor de linguagem](language-server.md).

## Configuração e edição

- Dê um clique duplo em uma dica de tipo inferido (inlay hint) para inserir sua anotação explícita `: Type`.
- Defina `ebi.server.path` para substituir o caminho do executável ou `ebi.server.arguments` (como `["ebi", "lsp", "--project", "/path/to/project.shrimplydb"]`) para fixar um contexto de projeto e, em seguida, recarregue a janela do VS Code.
