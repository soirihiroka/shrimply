# コンピュートサーバーのライセンス

コンピュートサーバー本体は GNU Affero General Public License バージョン 3 以降の下でライセンスされています。[compute-server/LICENSE](https://github.com/soirihiroka/shrimply/blob/main/compute-server/LICENSE) を参照してください。

GPU アクセラレーションは NVIDIA の [CUDA Toolkit およびディスプレイドライバー](https://docs.nvidia.com/cuda/eula/) に依存しています。また、サーバーはサードパーティ製のモデルの重みをオンデマンドでダウンロードします。これらの重みにはそれぞれ独自のライセンス条件が適用され、サーバーの AGPL ライセンスの対象にはなりません。

## 制限付きモデルライセンス

<a id="minimax-h3-license"></a>

### MiniMax H3

MiniMax H3 のビデオ生成モデルの重みは、**MiniMax H3 Community License Agreement** によって規定されています。利用は適用地域（Applicable Territory）に制限されており、欧州連合、英国、韓国、米国は除外されるほか、使用、配布、商用利用に関する追加の制限があります。モデルをダウンロードする前に、[アップストリームの MiniMax H3 ライセンス](https://huggingface.co/MiniMaxAI/MiniMax-H3/blob/main/LICENSE)をお読みください。

<a id="indextts-license"></a>

### IndexTTS

IndexTTS 2 および 2.5 は、**bilibili Model Use License Agreement** によって規定されています。モデルをダウンロードする前に同意書をお読みください。

- [アップストリームの IndexTTS ライセンス](https://github.com/index-tts/index-tts/blob/main/LICENSE)
- [Shrimply 同梱のコピー](https://github.com/soirihiroka/shrimply/blob/main/compute-server/src/api/tts/index_tts_2_0/LICENSE)

### VGGT-1B (VGGT-SLAM)

VGGT_SPARK および VGGT-1B モデルの重みは、**Creative Commons Attribution-NonCommercial 4.0 International (CC BY-NC 4.0)** の下でライセンスされています。

## その他の同梱モデルおよび通知

SAM 2.1（Apache 2.0）、PP-OCRv6 Small（Apache 2.0）、COLMAP（BSD 3-Clause）、VGGT-SLAM（BSD 2-Clause）、SALAD（GPLv3）、Wan（[Wan 2.1 1.3B](https://huggingface.co/Wan-AI/Wan2.1-T2V-1.3B-Diffusers)、[Wan 2.2 5B](https://huggingface.co/Wan-AI/Wan2.2-TI2V-5B-Diffusers)）など、その他のモデルの重みおよび依存関係は [compute-server/THIRDPARTY.md](https://github.com/soirihiroka/shrimply/blob/main/compute-server/THIRDPARTY.md) で管理されています。
