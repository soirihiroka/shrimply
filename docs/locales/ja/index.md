# Shrimply ドキュメント

## エディター

<span id="run-shrimply"></span><span id="create-a-project"></span><span id="open-a-project"></span>
- [インストール](editor/install.md)：[Linux](editor/linux.md) は Flatpak、[macOS](editor/macos.md) は Homebrew、[Windows](editor/windows.md) は WinGet、[Android](editor/android.md) は Obtainium でインストールするか、[shrimply.pages.dev/editor](https://shrimply.pages.dev/editor/) で実験的な [Web](editor/web.md) ビルドを試せます（実際の作業には非推奨）。
- [ワークスペース](editor/index.md)：プレビュー、インスペクター、メディアビン、コンテキストに応じて切り替わるスコープ、オーディオレベル監視。
- [メディア](editor/media.md)：対応フォーマット、MKV/WebM リマックス、Krita・Ebi・3D クリップ、字幕。
- <span id="build-a-timeline"></span>[タイムライン](editor/timeline.md)：トラック、ツールレール、ドラッグモード、ビートスナップ、録音、ショートカットプリセット。
- [トランジション](editor/transitions.md)：トップストリップハンドル、カットシーム、リンク解除されたモーションカット、ソース A/B プレビュー。
- [モディファイヤー](editor/effects.md)：ベクターおよびラスターステージ、マスキング、キャッシュベイク、キーフレーム、ペイントツール。
- <span id="save-and-export"></span>[書き出し](editor/export.md)、[タイムライン相互運用](editor/interchange.md)、[連携機能](editor/integrations.md)（[ローカル AI](editor/integrations/local-ai.md)および [Google AI](editor/integrations/google-ai.md)を含む）、[CLI](editor/cli.md)。

## Ebi

Ebi（Expression-based Interpreter）は、プロシージャルなモーショングラフィックスやプロパティ式のための Shrimply の言語です。

- [クイックスタート](ebi/quickstart.md)と[構文](ebi/syntax.md)：[変数](ebi/variables.md)、[関数](ebi/functions.md)、[データ型](ebi/types.md)。
- [レイアウト](ebi/layout.md)：フレックスコンテナー、スタイルユーティリティ、スクロール、[テキスト](ebi/layout/text.md)、[コード](ebi/code.md)、[数式](ebi/layout/tex.md)。
- [カラーとグラデーション](ebi/graphics.md)：知覚的な色混合、線形グラデーション、[マテリアルとエフェクト](ebi/graphics/materials-and-effects.md)、[テクスチャ](ebi/graphics/textures.md)、[シェーダー](ebi/graphics/shaders.md)。
- [要素](ebi/elements.md)と[チャート](ebi/charts.md)：パス、アイコン、画像、ビデオ、2D・3D カメラ、プロット。
- [アニメーション](ebi/animation.md)、[プロパティ式](ebi/expressions.md)、[Ebi CLI](ebi/cli.md)、[エディターのセットアップ](ebi/editor-setup.md)。

## サーバー

- [サーバー](servers/index.md)：コラボレーションサーバーや推論サーバーを実行する場面。
- [プロジェクトサーバー](servers/project-server.md)：共有プロジェクト、リビジョン履歴、同期メディア、ライブキャプチャリレー。
- [コンピュートサーバー](servers/compute-server.md)：音声処理、OCR、SAM 2 セグメンテーション、3D カメラトラッキング、ビデオ生成。

## プロジェクト

[コントリビュート](contributing.md) · [ライセンス](licenses.md)
