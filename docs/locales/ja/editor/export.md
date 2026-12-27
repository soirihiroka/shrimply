# 書き出し

ヘッダーバーの**書き出し**（<kbd>Ctrl+E</kbd> / <kbd>⌘E</kbd>）をクリックすると、タイムラインをビデオ、アニメーション、オーディオ、または字幕ファイルとしてレンダリングできます。別の動画編集ソフト向けの編集可能なタイムラインを書き出すには、[タイムライン相互運用](interchange.md)を参照してください。

<span id="export-types"></span>

## ビデオとアニメーション

GIF、Animated PNG、PNG、QuickTime Animation、FFV1 を除くすべてのビデオコーデックでは、キャンバスの幅と高さが偶数（2 で割り切れる値）である必要があります。

| ビデオコーデック | コンテナ | ハードウェアエンコーダー | 透過 |
| --- | --- | --- | --- |
| H.264、H.265 | MP4、MOV、MKV、AVI | NVIDIA NVENC（Linux、Windows）、Intel Quick Sync および AMD AMF（Windows）、VA-API（Linux 上の AMD および Intel）、VideoToolbox（macOS）、MediaCodec（Android）、WebCodecs（Web） | 非対応 |
| AV1 | MP4、MKV、WebM、AVI | NVIDIA NVENC（Linux、Windows）、Intel Quick Sync および AMD AMF（Windows）、WebCodecs（Web） | 非対応 |
| VP8 | MKV、WebM、AVI | CPU（対応環境では WebCodecs も使用可） | MKV、WebM（デスクトップ） |
| VP9 | MP4、MKV、WebM、AVI | CPU（対応環境では WebCodecs も使用可） | MKV、WebM（デスクトップ） |
| ProRes | MOV、MKV、AVI | CPU のみ | 4444 および 4444 XQ プロファイル |
| PNG | MOV、MKV、AVI | CPU のみ | 対応 |
| QuickTime Animation | MOV | CPU のみ | 対応 |
| FFV1 | MP4、MOV、MKV、AVI | CPU のみ | 対応 |
| Animated PNG | APNG | CPU のみ | 対応 |
| GIF | GIF | CPU のみ | 背景のアルファ値が `128` 未満 |

デスクトップでは H.264、H.265、AV1 に CPU フォールバックエンコーダーも備わっており、Android ではデバイスが提供している場合にソフトウェア MediaCodec エンコーダーへフォールバックできます。[Web エディター](web.md)では、書き出しダイアログがエンコード前に解像度とフレームレートをブラウザーの WebCodecs の機能と照合して検証します。

### 単一フレーム書き出し

書き出しダイアログを開かずに現在の再生ヘッド位置の静止 PNG を取得するには、タイムライン上のビデオクリップまたはビデオトラックを右クリックして**フレームをコピー**または**フレームを保存…**を選択します。

## オーディオ

選択したオーディオクリップを直接書き出すには、タイムライン上で右クリックして**オーディオを書き出す…**を選択するか、メインの**書き出し**ダイアログでオーディオのみの形式を選択します。

| オーディオコーデック | 単体オーディオファイル | ビデオコンテナ |
| --- | --- | --- |
| Shrimply AAC、AAC (FFmpeg) | なし | MP4、MOV、MKV、AVI |
| AudioToolbox AAC (macOS) | なし | MP4、MOV、MKV |
| Opus | Opus、Ogg | MP4、MKV、WebM |
| PCM (16-bit) | WAV | MP4、MOV、MKV、AVI |
| FLAC | FLAC、Ogg | MKV、AVI |
| MP3 | MP3 | MKV、AVI |
| Vorbis | Ogg | MKV、WebM |

## 字幕とプレーンテキスト

ビデオコンテナには字幕ストリームを直接埋め込むことができ（MP4/MOV では `MOV_TEXT`、WebM では `WebVTT`、MKV では `SubRip`）、単体の字幕ファイルとして書き出すこともできます。

| 形式またはオプション | 出力 |
| --- | --- |
| YTT | YouTube のスタイル、配置、ルビ注釈、時間指定スパン。 |
| ASS | スタイル、配置、回転、時間指定表示（縦書きテキストは横書きになります）。 |
| WebVTT | 強調、ルビ、キュー内タイミング、対応 CSS、配置（回転テキストは横書きになります）。 |
| SRT | テキストと強調（ルビは `base (annotation)` になります）。 |
| TXT | キュー間に改行と空行を入れたプレーンテキスト。 |
| トラック | 有効なトラックを 1 つのファイルに統合するか、トラックごとに `name-track-N.ext` を書き出します（空のキューはスキップされます）。 |

<span id="command-line-rendering"></span>
ヘッドレスのターミナルレンダリングについては、[CLI](cli.md#render-a-project) を参照してください。
