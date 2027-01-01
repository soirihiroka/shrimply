# VS Code

VS Code uzantısı (`editor/crates/ebi/editors/vscode`), `.ebi` sözdizimi vurgulaması sağlar ve `shrimply ebi lsp` sunucusuna bağlanır. Uzantı, güvenilmeyen çalışma alanlarında devre dışıdır.

## Kurulum

VSIX paketini yerel olarak derleyin ve yükleyin:

```console
$ cd editor/crates/ebi/editors/vscode
$ npm ci && npm run package
$ code --install-extension ebi-0.1.0.vsix
```

[Shrimply CLI](../../editor/cli.md) aracını yükleyin veya bağımsız `ebi-lsp` dosyasını `PATH` içine yerleştirin; bkz. [Dil Sunucusu](language-server.md).

## Yapılandırma ve düzenleme

- Açık `: Type` ek açıklamasını eklemek için çıkarılan tür ipucuna çift tıklayın.
- Yürütülebilir dosya yolunu geçersiz kılmak için `ebi.server.path` ayarını veya bir proje bağlamını sabitlemek için `ebi.server.arguments` (örneğin `["ebi", "lsp", "--project", "/path/to/project.shrimplydb"]`) ayarını yapın, ardından VS Code penceresini yeniden yükleyin.
