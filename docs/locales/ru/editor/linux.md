# Linux

## Требования

* Linux x86_64 (Fedora 44 или эквивалент).
* **GPU**: драйвер Vulkan 1.3. Для аппаратного декодирования и кодирования видео используется NVDEC/NVENC на NVIDIA и VA-API на AMD (Mesa RADV/RadeonSI) и Intel.
* **Аудио**: **PipeWire** или **PulseAudio** (одна только ALSA не поддерживается).

## Установка

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-nori.flatpakref
```

Пакеты Flatpak для ручной установки (`shrimply-nori-x86_64.flatpak`) также доступны в разделе [GitHub Releases](https://github.com/soirihiroka/shrimply/releases).

## Выбор GPU

Автоматический выбор сначала пытается использовать NVDEC, затем VA-API, а затем программное декодирование видео. Чтобы выбрать конкретный адаптер Vulkan, настройте **Настройки → Производительность → Устройство ускорения** и перезапустите приложение, или задайте `SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128`. Чтобы принудительно использовать аппаратный видеобэкенд, задайте `SHRIMPLY_GPU=nvdec` или `SHRIMPLY_GPU=vaapi`.

Для шумоподавления 3D-трассировки лучей на GPU Intel Xe и новее установите драйвер Intel Level Zero GPU для Open Image Denoise.
