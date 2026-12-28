# Dil Sunucusu

VS Code, Zed ve Neovim entegrasyonları, `PATH` üzerindeki tek başına çalışan `ebi-lsp` ikili dosyasına geçmeden önce `PATH`, `~/.local/bin/shrimply` ve standart macOS uygulama konumlarında [Shrimply CLI](../../editor/cli.md) aracını arar.

## Üzerine gelindiğinde canlı proje değerleri

`shrimply ebi lsp` kullanırken, kaydedilmiş bir `.ebi` dosyasındaki `reflect(...)` girdisinin üzerine gelmek, etkin Shrimply proje oturumlarındaki eşleşen her klip için çözümlenen değeri gösterir. Üst dizinlerdeki projeler otomatik olarak keşfedilir veya `--project /path/to/project.shrimplydb` parametresini açıkça geçirebilirsiniz. Canlı değerleri görmek için arabelleği kaydedin.

## Diğer LSP düzenleyicileri

Standart bir stdio LSP istemcisine sahip herhangi bir düzenleyici `shrimply ebi lsp` (veya `make -C editor/crates/ebi lsp-build` ile derlenmiş tek başına çalışan `ebi-lsp`) komutunu çalıştırabilir.
