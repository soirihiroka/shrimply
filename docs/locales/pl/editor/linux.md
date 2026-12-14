# Linux

## Wymagania

* System Linux x86_64 (Fedora 44 lub odpowiednik).
* **GPU**: sterownik Vulkan 1.3. Sprzętowe dekodowanie i kodowanie wideo wykorzystuje NVDEC/NVENC na kartach NVIDIA oraz VA-API na kartach AMD (Mesa RADV/RadeonSI) i Intel.
* **Dźwięk**: **PipeWire** lub **PulseAudio** (sama obsługa ALSA nie jest wspierana).

## Instalacja

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-nori.flatpakref
```

Ręczne pakiety Flatpak (`shrimply-nori-x86_64.flatpak`) są również dostępne w serwisie [GitHub Releases](https://github.com/soirihiroka/shrimply/releases).

## Wybór GPU

Automatyczny wybór sprawdza kolejno NVDEC, VA-API, a następnie programowe dekodowanie wideo. Aby wybrać konkretny adapter Vulkan, ustaw **Ustawienia → Wydajność → Urządzenie akceleracji** i uruchom ponownie program, albo ustaw `SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128`. Aby wymusić sprzętowy backend wideo, ustaw `SHRIMPLY_GPU=nvdec` lub `SHRIMPLY_GPU=vaapi`.

Aby korzystać z odszumiania śledzenia promieni 3D na kartach Intel Xe i nowszych GPU, zainstaluj sterownik Intel Level Zero GPU dla Open Image Denoise.
