# Linux

## Gereksinimler

- **İşletim Sistemi:** x86-64 Linux (Fedora 44 veya eşdeğeri).
- **GPU:** NVIDIA'da NVDEC/NVENC veya AMD (Mesa RADV/RadeonSI) ve Intel'de VA-API kullanan Vulkan 1.3 sürücüsü.
- **Ses:** PipeWire veya PulseAudio (yalnızca ALSA desteklenmez).
- **Paket yöneticisi:** [Flatpak](https://flatpak.org).

## Flatpak ile kurulum

Kullanıcı hesabınız için Shrimply Tumbleweed'i (`main` dalından sürekli güncellenen derlemeler) yükleyin:

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-tumbleweed.flatpakref
```

Tumbleweed'in yanına Shrimply Dev'i (`dev` dalından aktif geliştirme derlemeleri) yüklemek için:

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-dev.flatpakref
```

En son derlemelere güncellemek için:

```console
$ flatpak update dev.shrimply.Shrimply dev.shrimply.Shrimply.Dev
```

### Elle kurulum paketi

Bağımsız `shrimply-x86_64.flatpak` (Tumbleweed) ve `shrimply-dev-x86_64.flatpak` (Dev) paketleri [GitHub Sürümleri](https://github.com/soirihiroka/shrimply/releases) sayfasında da mevcuttur.

## GPU seçimi

Shrimply otomatik olarak önce NVDEC'i, ardından VA-API'yi, sonra da yazılım
video kod çözmeyi dener. Belirli bir Vulkan bağdaştırıcısı seçmek için
**Ayarlar → Performans → Hızlandırma Aygıtı** seçeneğini değiştirip yeniden
başlatın veya `SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128` değerini ayarlayın.
Donanım kod çözmeyi zorunlu kılmak için `SHRIMPLY_GPU=nvdec` veya
`SHRIMPLY_GPU=vaapi` değerini ayarlayın.

Intel Xe ve daha yeni GPU'larda 3B ışın izleme gürültü giderme için Open Image
Denoise adına Intel'in Level Zero GPU sürücüsünü yükleyin.
