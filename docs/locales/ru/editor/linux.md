# Linux

## Требования

- **ОС:** Linux x86-64 (Fedora 44 или эквивалент).
- **GPU:** драйвер Vulkan 1.3 с использованием NVDEC/NVENC на NVIDIA или VA-API на AMD (Mesa RADV/RadeonSI) и Intel.
- **Аудио:** PipeWire или PulseAudio (одна только ALSA не поддерживается).
- **Менеджер пакетов:** [Flatpak](https://flatpak.org).

## Установка через Flatpak

Установите Shrimply Tumbleweed (непрерывно обновляемые сборки из ветки `main`) для вашей учётной записи:

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-tumbleweed.flatpakref
```

Чтобы установить Shrimply Dev (актуальные сборки разработки из ветки `dev`) параллельно с Tumbleweed:

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-dev.flatpakref
```

Чтобы обновиться до последних сборок:

```console
$ flatpak update dev.shrimply.Shrimply dev.shrimply.Shrimply.Dev
```

### Автономный пакет

Автономные пакеты `shrimply-x86_64.flatpak` (Tumbleweed) и `shrimply-dev-x86_64.flatpak` (Dev) также доступны в разделе [GitHub Releases](https://github.com/soirihiroka/shrimply/releases).

## Выбор GPU

Shrimply автоматически пробует NVDEC, затем VA-API, а затем программное
декодирование видео. Чтобы выбрать конкретный адаптер Vulkan, измените
**Настройки → Производительность → Устройство ускорения** и перезапустите
приложение, либо задайте `SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128`. Задайте
`SHRIMPLY_GPU=nvdec` или `SHRIMPLY_GPU=vaapi`, чтобы потребовать аппаратное
декодирование.

Для шумоподавления 3D-трассировки лучей на GPU Intel Xe и новее установите
драйвер Intel Level Zero GPU для Open Image Denoise.
