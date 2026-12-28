# macOS

## Gereksinimler

- **İşletim Sistemi:** macOS 15 veya üzeri.
- **Donanım:** Metal ve VideoToolbox destekli Apple Silicon veya Intel Mac.

## Intel Mac’e kurulum

[Sürümler](https://github.com/soirihiroka/shrimply/releases) sayfasından kanalınız için `macos-x86_64.zip` arşivini indirin, ayıklayın ve uygulamayı Uygulamalar klasörüne taşıyın. Bu derlemeler ad-hoc imzalama kullanır. İsteğe bağlı RED ve Blackmagic RAW indirmeleri macOS'ta yalnızca Apple Silicon için mevcuttur.

## Homebrew ile kurulum (Apple Silicon)

Shrimply Tumbleweed'i (`main` dalından sürekli güncellenen derlemeler) yükleyin:

```console
$ brew install --cask soirihiroka/tap/shrimply
```

Tumbleweed'in yanına Shrimply Dev'i (`dev` dalından aktif geliştirme derlemeleri) `Shrimply Dev.app` olarak yüklemek için:

```console
$ brew install --cask soirihiroka/tap/shrimply-dev
```

En son derlemelere güncellemek için:

```console
$ brew upgrade --cask soirihiroka/tap/shrimply
$ brew upgrade --cask soirihiroka/tap/shrimply-dev
```

## Platform notları

- Her iki cask de kurulum ve yükseltme sırasında macOS karantina özniteliklerini otomatik olarak kaldırır (Shrimply ad-hoc imzalıdır).
- Shrimply, macOS'ta varsayılan olarak Liquid Glass pencere stilini kullanır; stilleri **Ayarlar → Görünüm** altından değiştirebilirsiniz.
