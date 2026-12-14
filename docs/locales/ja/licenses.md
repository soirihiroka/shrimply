# ライセンス

Shrimply は GNU General Public License（バージョン 3 以降）の下でライセンスされたフリーソフトウェアです。コンピュートサーバーは、別途 GNU Affero General Public License（バージョン 3 以降）の下でライセンスされています。

一部のオプション機能および GPU バックエンドは、個別のライセンス条項を持つベンダー SDK、ランタイム、またはモデルの重みに依存しています。これらの条項は該当するサードパーティコンポーネントに適用され、Shrimply の GPL または AGPL ライセンスによって置き換えられるものではありません。

## 非フリーの SDK およびコーデックに関する条項

| コンポーネント | 条項 |
| --- | --- |
| NVIDIA GPU インターフェース | GPU アクセラレーション機能では、NVIDIA の [CUDA Toolkit and display driver](https://docs.nvidia.com/cuda/eula/)、[OptiX SDK](https://developer.nvidia.com/designworks/optix/download)、[Optical Flow SDK](https://developer.nvidia.com/optical-flow-sdk)、および [Video Codec SDK](https://developer.nvidia.com/video-codec-sdk) を使用します。これらの機能をビルドまたは使用する前に、NVIDIA の条項をご確認ください。 |
| RED R3D および Blackmagic RAW | コーデックワーカーおよび IPC クレートは MIT ライセンスの下で提供されています。各ベンダー SDK および再配布可能なランタイムには、それぞれ独自の条項が適用されます：[RED R3D SDK License Agreement](https://www.reddigitalcinema.com/legal/red-r3d-sdk-license-agreement) および [Blackmagic RAW SDK Agreement](https://www.blackmagicdesign.com/support/modal/download-with-terms-start/bmd-braw-sdk-2)。セットアップ方法については、[非フリーコーデック](editor/integrations/nonfree-codecs.md)を参照してください。 |
| FDK AAC | オプションの FDK AAC ビルドには、[FDK AAC license](https://raw.githubusercontent.com/mstorsjo/fdk-aac/master/NOTICE) に基づく個別の通知、ソースコード提供義務、および特許要件が伴います。標準の Shrimply 書き出しでは、代わりにフリーの Shrimply AAC ライブラリをリンクします。 |

## その他のコンポーネントのライセンス

- **コンピュートサーバー：** [コンピュートサーバーのライセンス](compute-server/licenses.md)では、AGPLv3、MiniMax H3、IndexTTS、VGGT-1B、およびその他のダウンロードされるモデルの重みについて説明しています。
- **Ebi：** [同梱のアートワークとフォント](ebi/development.md#bundled-artwork-and-fonts)では、Microsoft Fluent UI System Icons、Google Material Symbols、RaTeX、および KaTeX 数式フォントについて説明しています。

完全な条項については、リポジトリの[メインライセンス](https://github.com/soirihiroka/shrimply/blob/main/LICENSE)、[コンピュートサーバーのライセンス](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE)、および[サードパーティ通知](https://github.com/soirihiroka/shrimply/blob/main/THIRDPARTY.md)をご覧ください。
