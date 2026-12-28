# Neovim

La integración de Neovim es compatible con archivos `.ebi` y archivos heredados `.sanim`. Utiliza
Neovim 0.11 o posterior y su cliente LSP integrado.

## Configuración

Clona el repositorio de Shrimply y añade esto a `init.lua`, usando la ruta absoluta
a tu copia local.

```lua
vim.opt.runtimepath:prepend('/path/to/shrimply/editor/crates/ebi/editors/neovim')
vim.lsp.enable('ebi')
```

Coloca estas líneas antes de cualquier comando explícito `filetype on` o
`filetype plugin indent on` en `init.lua`.

Instala la [CLI de Shrimply](../../editor/cli.md) o pon el ejecutable independiente `ebi-lsp`
en `PATH`. Consulta [Configuración del servidor de lenguaje](language-server.md) para ver el comando de
compilación independiente y los valores de proyecto en vivo. Abre un archivo Ebi y ejecuta
`:checkhealth vim.lsp` para comprobar si el servidor se adjuntó.

Para sobrescribir el comando, añade lo siguiente antes de `vim.lsp.enable('ebi')`.
Omite `--project` y su ruta para permitir que Shrimply descubra el proyecto a partir de cada
archivo guardado.

```lua
vim.lsp.config('ebi', {
  cmd = { '/path/to/shrimply', 'ebi', 'lsp', '--project', '/path/to/project.shrimplydb' },
})
```

Para un ejecutable independiente en una ubicación personalizada, usa
`cmd = { '/path/to/ebi-lsp' }`.

## Edición

Los búferes de Ebi usan comentarios `#` e indentación de cuatro espacios. El servidor de lenguaje
proporciona resaltado semántico y diagnósticos. Pulsa `K` para ver información al pasar el cursor o
`Ctrl-X Ctrl-O` en modo Insertar para el autocompletado. Usa `:lua vim.lsp.buf.definition()`
para ir a una definición y `:lua vim.lsp.buf.format()` para formatear el búfer.
Para mostrar las pistas de tipos inferidos para el búfer actual, ejecuta
`:lua vim.lsp.inlay_hint.enable(true, { bufnr = 0 })`.
