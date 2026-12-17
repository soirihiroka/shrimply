# Linux

## 要件

- **OS:** x86-64 Linux（Fedora 44 または同等環境）。
- **GPU:** Vulkan 1.3 ドライバー（NVIDIA では NVDEC/NVENC、AMD（Mesa RADV/RadeonSI）および Intel では VA-API を使用）。
- **オーディオ:** PipeWire または PulseAudio（ALSA 単体は非対応です）。
- **パッケージマネージャー:** [Flatpak](https://flatpak.org)。

## Flatpak でインストール

ユーザーアカウント向けに Shrimply Dev をインストールします。

```console
$ flatpak install --user https://soirihiroka.github.io/shrimply/shrimply-tumbleweed.flatpakref
```

最新のビルドに更新するには、以下を実行します。

```console
$ flatpak update dev.shrimply.Shrimply
```

### 手動バンドル

スタンドアロンの `shrimply-x86_64.flatpak` バンドルも [GitHub Releases](https://github.com/soirihiroka/shrimply/releases) で公開されています。

## GPU の選択

Shrimply は自動的に NVDEC、VA-API、ソフトウェアビデオデコードの順に試行します。特定の Vulkan アダプターを選択するには、**設定 → パフォーマンス → アクセラレーションデバイス** を変更して再起動するか、`SHRIMPLY_GPU_RENDER_NODE=/dev/dri/renderD128` を設定してください。ハードウェアデコードを必須にするには、`SHRIMPLY_GPU=nvdec` または `SHRIMPLY_GPU=vaapi` を設定します。

Intel Xe 以降の GPU で 3D レイトレーシングのノイズ除去を使用する場合は、Open Image Denoise 用の Intel Level Zero GPU ドライバーをインストールしてください。
