# macOS

## 要件

- **OS:** macOS 15 以降。
- **ハードウェア:** Metal および VideoToolbox に対応した Apple Silicon または Intel Mac。

## Intel Mac にインストール

[Releases](https://github.com/soirihiroka/shrimply/releases) からお使いのチャンネル用の `macos-x86_64.zip` アーカイブをダウンロードして展開し、アプリを Applications フォルダへ移動してください。これらのビルドはアドホック署名を使用しています。オプションの RED および Blackmagic RAW のダウンロードは macOS の Apple Silicon のみ対応しています。

## Homebrew でインストール (Apple Silicon)

Shrimply Tumbleweed（`main` からのローリングビルド）をインストールします:

```console
$ brew install --cask soirihiroka/tap/shrimply
```

Tumbleweed と並行して Shrimply Dev（`dev` からのアクティブ開発ビルド）を `Shrimply Dev.app` としてインストールするには:

```console
$ brew install --cask soirihiroka/tap/shrimply-dev
```

最新ビルドにアップデートするには:

```console
$ brew upgrade --cask soirihiroka/tap/shrimply
$ brew upgrade --cask soirihiroka/tap/shrimply-dev
```

## プラットフォームに関する注意

- どちらの cask も、インストールおよびアップグレード時に macOS の検疫属性を自動的に削除します（Shrimply はアドホック署名されています）。
- macOS 版の Shrimply はデフォルトで Liquid Glass ウィンドウスタイルを使用します。スタイルを変更するには **設定 → 外観** を開いてください。
