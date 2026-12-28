# Neovim

Neovim entegrasyonu `.ebi` ve eski `.sanim` dosyalarını destekler. Neovim 0.11 veya sonraki sürümlerini ve yerleşik LSP istemcisini kullanır.

## Kurulum

Shrimply deposunu klonlayın ve yerel kopyanızın mutlak yolunu kullanarak şunu `init.lua` dosyasına ekleyin.

```lua
vim.opt.runtimepath:prepend('/path/to/shrimply/editor/crates/ebi/editors/neovim')
vim.lsp.enable('ebi')
```

Bu satırları `init.lua` içindeki herhangi bir açık `filetype on` veya `filetype plugin indent on` komutundan önce yerleştirin.

[Shrimply CLI](../../editor/cli.md) aracını yükleyin veya tek başına çalışan `ebi-lsp` ikili dosyasını `PATH` üzerine ekleyin. Tek başına derleme komutu ve canlı proje değerleri için [Dil sunucusu kurulumu](language-server.md) sayfasına bakın. Bir Ebi dosyası açın ve sunucunun bağlanıp bağlanmadığını görmek için `:checkhealth vim.lsp` komutunu çalıştırın.

Komutu geçersiz kılmak için `vim.lsp.enable('ebi')` satırından önce aşağıdakini ekleyin. Shrimply'nin her kaydedilen dosyadan projeyi otomatik olarak keşfetmesine izin vermek için `--project` parametresini ve yolunu çıkarın.

```lua
vim.lsp.config('ebi', {
  cmd = { '/path/to/shrimply', 'ebi', 'lsp', '--project', '/path/to/project.shrimplydb' },
})
```

Özel bir konumdaki tek başına çalışan yürütülebilir dosya için `cmd = { '/path/to/ebi-lsp' }` kullanın.

## Düzenleme

Ebi arabellekleri `#` yorumları ve dört boşluklu girintileme kullanır. Dil sunucusu anlamsal vurgulama ve tanılamalar sağlar. Üzerine gelme bilgisi için `K` tuşuna veya Ekleme (Insert) modunda tamamlama için `Ctrl-X Ctrl-O` tuşlarına basın. Bir tanıma atlamak için `:lua vim.lsp.buf.definition()` ve arabelleği biçimlendirmek için `:lua vim.lsp.buf.format()` kullanın. Geçerli arabellek için çıkarılan tür ipuçlarını göstermek üzere `:lua vim.lsp.inlay_hint.enable(true, { bufnr = 0 })` komutunu çalıştırın.
