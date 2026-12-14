# VS Code

L'estensione per VS Code (`editor/crates/ebi/editors/vscode`) fornisce
l'evidenziazione della sintassi TextMate per `.ebi` e si collega a
`shrimply ebi lsp`.

* Fai doppio clic su un suggerimento inline di tipo inferito per inserire la
  relativa annotazione esplicita `: Type`.
* Imposta `ebi.server.path` per sovrascrivere il percorso dell'eseguibile,
  oppure `ebi.server.arguments` (ad esempio
  `["ebi", "lsp", "--project", "/path/to/project.shrimp"]`) per fissare un
  contesto di progetto. Ricarica la finestra di VS Code dopo aver modificato le
  impostazioni del server.
* L'estensione è disabilitata nei workspace non attendibili.

Per compilare e installare localmente il pacchetto VSIX:

```console
$ cd editor/crates/ebi/editors/vscode
$ npm ci && npm run package
$ code --install-extension ebi-0.1.0.vsix
```
