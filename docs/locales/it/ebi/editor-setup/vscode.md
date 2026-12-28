# VS Code

L'estensione per VS Code (`editor/crates/ebi/editors/vscode`) fornisce l'evidenziazione della sintassi per `.ebi` e si collega a `shrimply ebi lsp`. L'estensione è disabilitata nei workspace non attendibili.

## Installazione

Compila e installa localmente il pacchetto VSIX:

```console
$ cd editor/crates/ebi/editors/vscode
$ npm ci && npm run package
$ code --install-extension ebi-0.1.0.vsix
```

Installa la [CLI di Shrimply](../../editor/cli.md) oppure posiziona il binario autonomo `ebi-lsp` in `PATH`; vedi [Language Server](language-server.md).

## Configurazione e modifica

- Fai doppio clic su un suggerimento inline di tipo inferito per inserire la relativa annotazione esplicita `: Type`.
- Imposta `ebi.server.path` per sovrascrivere il percorso dell'eseguibile, oppure `ebi.server.arguments` (come `["ebi", "lsp", "--project", "/path/to/project.shrimplydb"]`) per fissare un contesto di progetto, quindi ricarica la finestra di VS Code.
