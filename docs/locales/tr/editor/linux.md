# Linux

## Gereksinimler

* x86_64 Linux (Fedora 44 veya eşdeğeri).
* **GPU**: Vulkan 1.3 sürücüsü. Donanım video kod çözme/kodlama NVIDIA'da NVDEC/NVENC, AMD (Mesa RADV/RadeonSI) ve Intel'de VA-API kullanır.
* **Ses**: **PipeWire** veya **PulseAudio** (yalnızca ALSA desteklenmez).

## Kurulum

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-nori.flatpakref
```

Elle kurulan Flatpak paketleri (`shrimply-nori-x86_64.flatpak`) [GitHub Sürümleri](https://github.com/soirihiroka/shrimply/releases) sayfasında da mevcuttur.

## GPU seçimi

Otomatik seçim önce NVDEC'i, ardından VA-API'yi, sonra da yazılım video kod çözmeyi dener. Belirli bir Vulkan bağdaştırıcısı seçmek için **Ayarlar → Performans → Hızlandırma Aygıtı** seçeneğini ayarlayıp yeniden başlatın veya `SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128` değerini ayarlayın. Donanım video arka ucu gerektirmek için `SHRIMPLY_GPU=nvdec` veya `SHRIMPLY_GPU=vaapi` değerini ayarlayın.

Intel Xe ve daha yeni GPU'larda 3B ışın izleme gürültü giderme için Open Image Denoise için Intel'in Level Zero GPU sürücüsünü yükleyin.
