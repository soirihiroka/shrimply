# Linux

## Требования

- **ОС:** Linux x86-64 (Fedora 44 или эквивалент).
- **GPU:** драйвер Vulkan 1.3 с использованием NVDEC/NVENC на NVIDIA или VA-API на AMD (Mesa RADV/RadeonSI) и Intel.
- **Аудио:** PipeWire или PulseAudio (одна только ALSA не поддерживается).
- **Менеджер пакетов:** [Flatpak](https://flatpak.org).

## Установка через Flatpak

Установите Shrimply Dev для вашей учётной записи пользователя:

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-tumbleweed.flatpakref
```

Чтобы обновиться до последней сборки:

```console
$ flatpak update dev.shrimply.Shrimply
```

### Автономный пакет

Автономные пакеты `shrimply-x86_64.flatpak` также доступны на странице
[GitHub Releases](https://github.com/soirihiroka/shrimply/releases).

## Выбор GPU

Shrimply автоматически пробует NVDEC, затем VA-API, а затем программное
декодирование видео. Чтобы выбрать конкретный адаптер Vulkan, измените
**Настройки → Производительность → Устройство ускорения** и перезапустите
приложение, либо задайте `SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128`. Задайте
`SHRIMPLY_GPU=nvdec` или `SHRIMPLY_GPU=vaapi`, чтобы потребовать аппаратное
декодирование.

Для шумоподавления 3D-трассировки лучей на GPU Intel Xe и новее установите
драйвер Intel Level Zero GPU для Open Image Denoise.
