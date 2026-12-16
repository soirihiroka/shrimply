# 読み込み

デスクトップでは、**プロジェクトを開く** を選択してプロジェクトまたはタイムラインファイルを選び、変換後の `.shrimp` プロジェクトの保存先を選択します。作業を続ける前に、読み込み時の警告を確認し、変換後の編集内容を元のものと見比べてください。

## 対応プロジェクト形式

| エディターまたは形式 | ファイル |
| --- | --- |
| [Kdenlive](import/kdenlive.md) | `.kdenlive` |
| [OpenTimelineIO](import/otio.md) | `.otio` |
| [Adobe Premiere Pro](import/premiere.md) | `.prproj`、Final Cut Pro 7 XML（`.xml`） |
| [Final Cut Pro](import/final-cut-pro.md) | `.fcpxml`、`.fcpxmld`（`Info.fcpxml`）、Final Cut Pro 7 XML（`.xml`） |
| [DaVinci Resolve](import/davinci-resolve.md) | `.drp`、`.drt`、`.otio`、`.fcpxml`、`.xml` |
| Sony / MAGIX VEGAS Pro | `.veg` |

ファイルピッカーで `.fcpxmld` バンドルがフォルダーとして表示される場合は、その中にある `Info.fcpxml` を開いてください。

## 読み込み時のメディア処理

参照されているメディアは、元のタイムラインにあるパスで利用できる状態を保ってください。読み込んだプロジェクトを保存すると、リマックスされた MKV および WebM メディアが新しい `.shrimp` ファイルの横に MP4 として書き出されます。ソースを共有するクリップは 1 つの MP4 を共有します。見つからない MKV または WebM ファイルがある場合は、読み込む前に再リンクしてください。その他の見つからないファイルは、Shrimply 内で再リンクできるようにリンクされたまま保持されます。

読み込んだタイムラインをターミナルからレンダリングするには、最初にエディターで開いて `.shrimp` として保存してください。[CLI](cli.md#render-a-project)を参照してください。

## VEGAS Pro

メディアの相対パスを維持したまま、元の `.veg` ファイルを開きます。トラック、カット、トリミング、グループが読み込まれ、マーカーはコメントに変換されます。再生速度とフェードを確認してください。残したいタイトル、生成メディア、ネストしたプロジェクト、エフェクトは、読み込み前に VEGAS でレンダリングしてください。
