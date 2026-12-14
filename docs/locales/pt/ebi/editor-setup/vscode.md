# VS Code

A extensão do VS Code (`editor/crates/ebi/editors/vscode`) fornece realce de
sintaxe TextMate para `.ebi` e conecta-se a `shrimply ebi lsp`.

* Dê um clique duplo em uma dica de tipo inferido (inlay hint) para inserir sua anotação
  explícita `: Type`.
* Defina `ebi.server.path` para substituir o caminho do executável ou
  `ebi.server.arguments` (por exemplo,
  `["ebi", "lsp", "--project", "/path/to/project.shrimp"]`) para fixar um
  contexto de projeto. Recarregue a janela do VS Code após alterar as configurações do servidor.
* A extensão fica desabilitada em workspaces não confiáveis.

Para compilar e instalar o VSIX localmente:

```console
$ cd editor/crates/ebi/editors/vscode
$ npm ci && npm run package
$ code --install-extension ebi-0.1.0.vsix
```
