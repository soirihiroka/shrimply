# 連携機能

外部アプリケーション、AI バックエンド、カメラ RAW デコーダー、コード補完は **設定 → 連携** で設定できます（`shrimply` と `ebi` を `PATH` にインストールする方法は [CLI](cli.md) を参照してください）:

- [メディアリンクの貼り付け](media.md#pasting-media-links) を使うと、yt-dlp を経由して YouTube や X から読み込んだり、Pixabay の直接ファイルリンクを読み込んだりできます。
- [Blender](integrations/blender.md): `.blend` シーンをビデオトラック上で直接レンダリングし、インスペクターでシーン、ビューレイヤー、カメラを選択できます（ローカルのデスクトッププロジェクトのみ。[Project Server](../servers/project-server.md) には非対応）。
- [Manim](integrations/manim.md): タイムライン上で ManimGL の Python シーンを実行し、パラメーターをインスペクターのコントロールとして操作できます（ローカルのデスクトッププロジェクトのみ。[Project Server](../servers/project-server.md) には非対応）。
- [非フリーコーデック](integrations/nonfree-codecs.md): デスクトップ版で RED R3D（`.r3d`）および Blackmagic RAW（`.braw`）クリップをデコードします。
- [ローカル AI](integrations/local-ai.md): セルフホストの [Inference Server](../servers/compute-server.md) を介して、音声文字起こし・合成、ボイス変換、動画・音声生成、SAM 2 セグメンテーション、3D カメラトラッキング、プレビュー OCR を利用できます。
- [Google AI](integrations/google-ai.md): Google AI API キーを使用してクラウド上で動画・音声を生成します。
- [GitHub Copilot](integrations/copilot.md): ソースエディターで [プロパティ式](../ebi/expressions.md) や `.ebi` ファイルのインライン補完を利用できます。

## ソースの信頼

Blender および Manim ファイルはユーザーアカウントの権限でコードを実行するため、Shrimply は信頼されていないパスを検査またはレンダリングする前に承認を求めます。

- **N 個のファイルを信頼** は、それらの正確なファイルパスを今後の編集も含めて承認します。
- **N 個のフォルダーを信頼** は、新しく作成されるファイルを含め、それらのフォルダー配下のすべてを承認します。

承認設定は `.shrimplydb` プロジェクトファイル内ではなく、**設定 → 信頼**（信頼済みソース）に保存されます。ファイルを信頼済みパスの外へ移動すると、再び確認が表示されます。信頼はそのファイルがインポートまたは実行するあらゆる対象に適用されます。サンドボックスではないため、ご自身で管理しているか信頼できるファイルのみを承認してください。

[Ebi](../ebi/quickstart.md)（`.ebi`）シーンは Ebi の制限付きインタープリター内で実行され、外部プログラムを実行しません。
