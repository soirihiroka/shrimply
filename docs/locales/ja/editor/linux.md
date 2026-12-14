# Linux

## 要件

* x86_64 Linux（Fedora 44 または同等環境）。
* **GPU**: Vulkan 1.3 ドライバー。ハードウェアによるビデオのデコード／エンコードは、NVIDIA では NVDEC/NVENC を、AMD（Mesa RADV/RadeonSI）および Intel では VA-API を使用します。
* **オーディオ**: **PipeWire** または **PulseAudio**（ALSA 単体は非対応です）。

## インストール

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-nori.flatpakref
```

手動インストール用の Flatpak バンドル（`shrimply-nori-x86_64.flatpak`）も [GitHub Releases](https://github.com/soirihiroka/shrimply/releases) で公開されています。

## GPU の選択

自動選択では、NVDEC、VA-API、ソフトウェアビデオデコードの順に試行されます。特定の Vulkan アダプターを選択するには、**設定 → パフォーマンス → アクセラレーションデバイス** を設定して再起動するか、`SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128` を設定してください。ハードウェアビデオバックエンドを必須にするには、`SHRIMPLY_GPU=nvdec` または `SHRIMPLY_GPU=vaapi` を設定します。

Intel Xe 以降の GPU で 3D レイトレーシングのノイズ除去を使用する場合は、Open Image Denoise 用の Intel Level Zero GPU ドライバーをインストールしてください。
