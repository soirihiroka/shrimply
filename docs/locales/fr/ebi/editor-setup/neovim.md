# Neovim

L’intégration Neovim prend en charge les fichiers `.ebi` et les anciens fichiers `.sanim`. Elle utilise
Neovim 0.11 ou version ultérieure ainsi que son client LSP intégré.

## Configuration

Clonez le dépôt Shrimply et ajoutez ceci dans `init.lua`, en utilisant le chemin absolu
de votre copie locale.

```lua
vim.opt.runtimepath:prepend('/path/to/shrimply/editor/crates/ebi/editors/neovim')
vim.lsp.enable('ebi')
```

Placez ces lignes avant toute commande explicite `filetype on` ou
`filetype plugin indent on` dans `init.lua`.

Installez la [CLI Shrimply](../../editor/cli.md) ou placez le binaire autonome `ebi-lsp`
dans `PATH`. Consultez la [configuration du serveur de langage](language-server.md) pour la commande
de compilation autonome et les valeurs du projet en direct. Ouvrez un fichier Ebi et exécutez
`:checkhealth vim.lsp` pour vérifier si le serveur s’est connecté.

Pour remplacer la commande, ajoutez ce qui suit avant `vim.lsp.enable('ebi')`.
Omettez `--project` et son chemin pour laisser Shrimply détecter le projet à partir de chaque
fichier enregistré.

```lua
vim.lsp.config('ebi', {
  cmd = { '/path/to/shrimply', 'ebi', 'lsp', '--project', '/path/to/project.shrimplydb' },
})
```

Pour un exécutable autonome situé à un emplacement personnalisé, utilisez
`cmd = { '/path/to/ebi-lsp' }`.

## Édition

Les tampons Ebi utilisent des commentaires `#` et une indentation de quatre espaces. Le serveur de langage
fournit la coloration sémantique et les diagnostics. Appuyez sur `K` pour afficher les informations au survol ou
sur `Ctrl-X Ctrl-O` en mode Insertion pour l’autocomplétion. Utilisez `:lua vim.lsp.buf.definition()`
pour aller à une définition et `:lua vim.lsp.buf.format()` pour formater le tampon.
Pour afficher les indications de type inférés pour le tampon courant, exécutez
`:lua vim.lsp.inlay_hint.enable(true, { bufnr = 0 })`.
