# Neovim

A integração do Neovim oferece suporte a arquivos `.ebi` e arquivos `.sanim` legados. Ela usa o
Neovim 0.11 ou posterior e seu cliente LSP integrado.

## Configuração

Clone o repositório do Shrimply e adicione isto ao `init.lua`, usando o caminho
absoluto para o seu checkout.

```lua
vim.opt.runtimepath:prepend('/path/to/shrimply/editor/crates/ebi/editors/neovim')
vim.lsp.enable('ebi')
```

Coloque essas linhas antes de qualquer comando explícito `filetype on` ou
`filetype plugin indent on` no `init.lua`.

Instale a [CLI do Shrimply](../../editor/cli.md) ou coloque o `ebi-lsp` autônomo
no `PATH`. Consulte a [Configuração do servidor de linguagem](language-server.md) para obter o comando
de compilação autônoma e os valores de projeto ao vivo. Abra um arquivo Ebi e execute
`:checkhealth vim.lsp` para ver se o servidor foi anexado.

Para substituir o comando, adicione o seguinte antes de `vim.lsp.enable('ebi')`.
Omita `--project` e seu caminho para permitir que o Shrimply descubra o projeto a partir de cada
arquivo salvo.

```lua
vim.lsp.config('ebi', {
  cmd = { '/path/to/shrimply', 'ebi', 'lsp', '--project', '/path/to/project.shrimplydb' },
})
```

Para um executável autônomo em um local personalizado, use
`cmd = { '/path/to/ebi-lsp' }`.

## Edição

Buffers Ebi usam comentários `#` e recuo de quatro espaços. O servidor de linguagem
fornece realce semântico e diagnósticos. Pressione `K` para exibir informações ao passar o cursor ou
`Ctrl-X Ctrl-O` no modo Insert para autocompletar. Use `:lua vim.lsp.buf.definition()`
para ir para uma definição e `:lua vim.lsp.buf.format()` para formatar o buffer.
Para mostrar dicas de tipo inferido para o buffer atual, execute
`:lua vim.lsp.inlay_hint.enable(true, { bufnr = 0 })`.
