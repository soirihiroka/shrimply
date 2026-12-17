# ライセンス

Shrimply は GNU General Public License（バージョン 3 以降）の下でライセンスされたフリーソフトウェアです。[コンピュートサーバー](servers/compute-server.md)は、別途 GNU Affero General Public License（バージョン 3 以降）の下でライセンスされています。

オプションの GPU バックエンド、コーデック、およびダウンロードされるモデルの重みには、それぞれ独自のライセンス条項が適用されます。これらの条項は該当するサードパーティコンポーネントに適用され、Shrimply の GPL または AGPL ライセンスによって置き換えられるものではありません。

## 非フリーの SDK およびコーデックに関する条項

| コンポーネント | 条項 |
| --- | --- |
| NVIDIA GPU インターフェース | GPU アクセラレーション機能では、NVIDIA の [CUDA Toolkit and display driver](https://docs.nvidia.com/cuda/eula/)、[OptiX SDK](https://developer.nvidia.com/designworks/optix/download)、[Optical Flow SDK](https://developer.nvidia.com/optical-flow-sdk)、および [Video Codec SDK](https://developer.nvidia.com/video-codec-sdk) を使用します。これらの機能をビルドまたは使用する前に、NVIDIA の条項をご確認ください。 |
| RED R3D および Blackmagic RAW | コーデックワーカーおよび IPC クレートは MIT ライセンスの下で提供されています。各ベンダー SDK および再配布可能なランタイムには、それぞれ独自の条項が適用されます：[RED R3D SDK License Agreement](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement) および [Blackmagic RAW SDK Agreement](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2)。セットアップ方法については、[非フリーコーデック](editor/integrations/nonfree-codecs.md)を参照してください。 |
| FDK AAC | オプションの FDK AAC ビルドには、[FDK AAC license](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE) に基づく個別の通知、ソースコード提供義務、および特許要件が伴います。標準の Shrimply 書き出しでは、代わりにフリーの Shrimply AAC ライブラリをリンクします。 |

## コンピュートサーバーとモデルの重み

コンピュートサーバー本体は GNU Affero General Public License（バージョン 3 以降）の下でライセンスされています（[compute-server/LICENSE](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE)）。ダウンロードされるサードパーティ製のモデルの重みには、それぞれのライセンス契約が適用されます。

<a id="minimax-h3-license"></a>

### MiniMax H3

MiniMax H3 のビデオ生成モデルの重みは、**MiniMax H3 Community License Agreement** によって規定されています。利用は適用地域（Applicable Territory。欧州連合、英国、韓国、米国は除外されます）に制限されており、使用、配布、商用利用に関する追加の制限があります。モデルをダウンロードする前に、[アップストリームの MiniMax H3 ライセンス](https://huggingface.co/MiniMaxAI/MiniMax-H3/blob/main/LICENSE)をお読みください。

<a id="indextts-license"></a>

### IndexTTS

IndexTTS 2 および 2.5 は、**bilibili Model Use License Agreement** によって規定されています。モデルをダウンロードする前に同意書をお読みください。

- [アップストリームの IndexTTS ライセンス](https://github.com/index-tts/index-tts/blob/main/LICENSE)
- [Shrimply 同梱のコピー](https://github.com/soirihiroka/shrimply/blob/main/compute-server/src/api/tts/index_tts_2_0/LICENSE)

### VGGT-1B (VGGT-SLAM)

VGGT_SPARK および VGGT-1B モデルの重みは、**Creative Commons Attribution-NonCommercial 4.0 International (CC BY-NC 4.0)** の下でライセンスされています。

### その他のモデルおよび通知

SAM 2.1（Apache 2.0）、PP-OCRv6 Small（Apache 2.0）、COLMAP（BSD 3-Clause）、VGGT-SLAM（BSD 2-Clause）、SALAD（GPLv3）、Wan（[Wan 2.1 1.3B](https://huggingface.co/Wan-AI/Wan2.1-T2V-1.3B-Diffusers)、[Wan 2.2 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B-Diffusers)）など、その他のモデルの重みおよび依存関係は [compute-server/THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/compute-server/THIRDPARTY.md) に記載されています。

## Ebi に同梱のアートワークとフォント

Ebi にはオープンソースライセンスの下でサードパーティのアイコンカタログと数式フォントが同梱されています。Microsoft Fluent UI System Icons、Google Material Symbols、RaTeX、および KaTeX フォントの通知へのリンクは [Ebi の開発](ebi/development.md#bundled-artwork-and-fonts)を参照してください。完全な条項については、リポジトリの[メインライセンス](https://github.com/soirihiroka/shrimply/blob/main/LICENSE)および[サードパーティ通知](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)をご覧ください。
