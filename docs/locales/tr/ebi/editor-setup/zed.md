# Zed

Zed uzantısı (`editor/crates/ebi/editors/zed`), stdio üzerinden `shrimply ebi lsp` sunucusuna bağlanır.

## Kurulum

Uzantıyı depo kök dizininden derleyin ve yükleyin:

```console
$ make -C editor/crates/ebi/editors/zed target
$ make -C editor/crates/ebi/editors/zed install
```

[Shrimply CLI](../../editor/cli.md) aracını yükleyin veya bağımsız `ebi-lsp` dosyasını `PATH` içine yerleştirin; bkz. [Dil Sunucusu](language-server.md).

## Yapılandırma

Özel bir yürütülebilir dosyayı işaret etmek veya bir `.shrimplydb` proje bağlamını sabitlemek için Zed'in `settings.json` dosyasına ekleyin:

```json
{
  "languages": {
    "Ebi": {
      "language_servers": ["ebi-lsp"],
      "semantic_tokens": "full",
      "inlay_hints": { "enabled": true }
    }
  },
  "lsp": {
    "ebi-lsp": {
      "binary": {
        "path": "/absolute/path/to/shrimply",
        "arguments": ["ebi", "lsp", "--project", "/path/to/project.shrimplydb"]
      }
    }
  }
}
```
