# Servidor de linguagem

As integrações do VS Code, Zed e Neovim verificam a
[CLI do Shrimply](../../editor/cli.md) em `PATH`, `~/.local/bin/shrimply` e
nos locais padrão de aplicativos do macOS antes de recorrer ao `ebi-lsp` autônomo em
`PATH`.

## Valores de projeto ao vivo ao passar o cursor

Ao usar `shrimply ebi lsp`, passar o cursor sobre uma entrada `reflect(...)` em um arquivo
`.ebi` salvo mostra o valor resolvido para cada clipe correspondente em sessões de projeto
ativas do Shrimply. Projetos em diretórios ancestrais são descobertos
automaticamente, ou passe `--project /path/to/project.shrimplydb` explicitamente.
Salve o buffer para ver os valores ao vivo.

## Outros editores LSP

Qualquer editor com um cliente LSP stdio padrão pode executar `shrimply ebi lsp` (ou
um `ebi-lsp` autônomo compilado com `make -C editor/crates/ebi lsp-build`).
