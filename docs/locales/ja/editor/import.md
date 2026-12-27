# 読み込み

デスクトップでは、**プロジェクトを開く** を選択して別の動画編集ソフトのプロジェクトまたはタイムラインファイルを選び、変換後の `.shrimp` プロジェクトの保存先を指定します。作業を続ける前に変換時の警告を確認し、タイムラインの内容を元の編集と見比べてください。

## 対応するプロジェクトおよびタイムライン形式

| エディターまたは形式 | 対応ファイル |
| --- | --- |
| [Adobe Premiere Pro](import/premiere.md) | `.prproj`、Final Cut Pro 7 XML（`.xml`） |
| [Final Cut Pro](import/final-cut-pro.md) | `.fcpxml`、`.fcpxmld`（`Info.fcpxml`）、Final Cut Pro 7 XML（`.xml`） |
| [DaVinci Resolve](import/davinci-resolve.md) | `.drp`、`.drt`、`.otio`、`.fcpxml`、`.xml` |
| [VEGAS Pro](import/vegas.md) | `.veg` |
| [Kdenlive](import/kdenlive.md) | `.kdenlive` |
| [OpenTimelineIO](import/otio.md) | `.otio` |

ファイルピッカーで `.fcpxmld` バンドルがフォルダーとして開く場合は、その中にある `Info.fcpxml` を選択してください。

## 読み込み時のメディア処理

参照されているメディアは、元のタイムラインに記録されたパスに配置したままにしてください（別のマシンへプロジェクトを移動する場合は、同じ相対フォルダー構成を保ってください）。保存時に、Shrimply は各 MKV・WebM ファイルのストリームを再エンコードせず、プロジェクトと同じフォルダーに一度だけコピーします。可能な場合は MP4 を使用し、VP8 など必要な場合は MKV を使用します。見つからないメディアは後で再リンクできます。

読み込んだタイムラインをターミナルからレンダリングするには、最初にエディターで開いて `.shrimp` として保存してください。[CLI](cli.md#render-a-project)を参照してください。
