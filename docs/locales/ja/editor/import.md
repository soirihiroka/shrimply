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

参照されているメディアは、元のタイムラインに記録されたパスに配置したままにしてください（別のマシンへプロジェクトを移動する場合は、同じ相対フォルダー構成を保ってください）。変換後のプロジェクトを保存すると、参照されている MKV および WebM ソースは新しい `.shrimp` ファイルの横にロスレスで MP4 へリマックスされ、同じソースを参照するクリップ同士で 1 つの MP4 を共有します。見つからない MKV または WebM ファイルがある場合は変換前に元のエディターで再リンクしてください。その他のオフラインファイルは保存済みのパスを保持するため、Shrimply 内で再リンクできます。

読み込んだタイムラインをターミナルからレンダリングするには、最初にエディターで開いて `.shrimp` として保存してください。[CLI](cli.md#render-a-project)を参照してください。
