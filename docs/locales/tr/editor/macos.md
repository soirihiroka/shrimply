# macOS

## Gereksinimler

- **İşletim Sistemi:** macOS 15 veya üzeri.
- **Donanım:** Apple Silicon veya Intel Mac.

## Intel Mac’e kurulum

[Sürümler](https://github.com/soirihiroka/shrimply/releases) sayfasından `macos-x86_64.zip` arşivini indirin, arşivi açın ve uygulamayı Uygulamalar klasörüne taşıyın.

## Homebrew ile kurulum (Apple Silicon)

Shrimply cask'ini kurun:

```console
$ brew install --cask soirihiroka/tap/shrimply
```

En son derlemeye güncellemek için:

```console
$ brew upgrade --cask soirihiroka/tap/shrimply
```

## Platform notları

- Cask, kurulum ve yükseltme sırasında macOS karantina özniteliklerini otomatik
  olarak kaldırır (Shrimply geçici/ad-hoc olarak imzalanmıştır).
- Shrimply, macOS'ta varsayılan olarak Liquid Glass pencere stilini kullanır;
  stilleri **Ayarlar → Görünüm** bölümünden değiştirin.
