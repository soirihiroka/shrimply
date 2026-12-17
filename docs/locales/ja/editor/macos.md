# macOS

## 要件

- **OS:** macOS 15 以降。
- **ハードウェア:** Apple Silicon Mac。
- **パッケージマネージャー:** [Homebrew](https://brew.sh)。

## Homebrew でインストール

Shrimply の cask をインストールします。

```console
$ brew install --cask soirihiroka/tap/shrimply
```

最新のビルドに更新するには、以下を実行します。

```console
$ brew upgrade --cask soirihiroka/tap/shrimply
```

## プラットフォームに関する注意

- cask はインストールおよびアップグレード時に macOS の検疫（quarantine）属性を自動的に削除します（Shrimply はアドホック署名されています）。
- macOS では、Shrimply のデフォルトのウィンドウスタイルは Liquid Glass です。スタイルは **設定 → 外観** で変更できます。
