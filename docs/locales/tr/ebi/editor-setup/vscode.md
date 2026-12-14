# VS Code

VS Code uzantısı (`editor/crates/ebi/editors/vscode`), `.ebi` TextMate sözdizimi vurgulaması sağlar ve `shrimply ebi lsp` sunucusuna bağlanır.

* Açık `: Type` ek açıklamasını eklemek için çıkarılan tür ipucuna çift tıklayın.
* Yürütülebilir dosya yolunu geçersiz kılmak için `ebi.server.path` ayarını veya bir proje bağlamını sabitlemek için `ebi.server.arguments` (örneğin `["ebi", "lsp", "--project", "/path/to/project.shrimp"]`) ayarını yapın. Sunucu ayarlarını değiştirdikten sonra VS Code penceresini yeniden yükleyin.
* Uzantı, güvenilmeyen çalışma alanlarında devre dışıdır.

VSIX paketini yerel olarak derlemek ve yüklemek için:

```console
$ cd editor/crates/ebi/editors/vscode
$ npm ci && npm run package
$ code --install-extension ebi-0.1.0.vsix
```
