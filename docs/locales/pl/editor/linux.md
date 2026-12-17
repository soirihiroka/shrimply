# Linux

## Wymagania

- **System operacyjny:** Linux x86-64 (Fedora 44 lub odpowiednik).
- **GPU:** sterownik Vulkan 1.3 z wykorzystaniem NVDEC/NVENC na NVIDIA lub VA-API na AMD (Mesa RADV/RadeonSI) i Intel.
- **Dźwięk:** PipeWire lub PulseAudio (sama obsługa ALSA nie jest wspierana).
- **Menedżer pakietów:** [Flatpak](https://flatpak.org).

## Instalacja za pomocą Flatpak

Zainstaluj Shrimply Dev dla swojego konta użytkownika:

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-tumbleweed.flatpakref
```

Aby zaktualizować do najnowszej kompilacji:

```console
$ flatpak update dev.shrimply.Shrimply
```

### Ręczny pakiet

Samodzielne pakiety `shrimply-x86_64.flatpak` są również dostępne w serwisie
[GitHub Releases](https://github.com/soirihiroka/shrimply/releases).

## Wybór GPU

Shrimply automatycznie próbuje NVDEC, potem VA-API, a następnie programowe
dekodowanie wideo. Aby wybrać konkretny adapter Vulkan, zmień
**Ustawienia → Wydajność → Urządzenie akceleracji** i uruchom ponownie program,
albo ustaw `SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128`. Ustaw
`SHRIMPLY_GPU=nvdec` lub `SHRIMPLY_GPU=vaapi`, aby wymusić dekodowanie sprzętowe.

Aby korzystać z odszumiania śledzenia promieni 3D na kartach Intel Xe i nowszych
GPU, zainstaluj sterownik Intel Level Zero GPU dla Open Image Denoise.
