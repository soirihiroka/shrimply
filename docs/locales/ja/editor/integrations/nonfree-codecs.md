# 非フリーコーデック

Linux、macOS、Windows のデスクトップビルドでは、プロプライエタリなベンダー SDK をメインのエディターバイナリに同梱することなく、分離されたワーカープロセスを通じてローカルの RED R3D（`.r3d`）および Blackmagic RAW（`.braw`）素材をデコードできます。

## 形式別のセットアップ

| 形式 | 対応環境 | セットアップ |
| --- | --- | --- |
| RED R3D (`.r3d`) | Linux x86-64 Flatpak、Apple Silicon macOS アプリ、Windows x86-64 ビルド | **設定 → 連携機能 → 非フリーコーデック** を開き、ベンダーの使用許諾契約を確認してアダプターとランタイムライブラリをダウンロードし、新しいクリップに対するデコードをオンにしてください。 |
| Blackmagic RAW (`.braw`) およびカスタムビルド | ソースビルド | ベンダー SDK に対してワーカーとベンダーアダプターをビルドし、`SHRIMPLY_BRAW_WORKER` または `SHRIMPLY_RED_WORKER` にワーカー実行ファイルのパスを指定してください。SDK バージョンおよびビルドフラグについては、[vendor/nonfree-codec/README.md](https://github.com/soirihiroka/shrimply/tree/main/vendor/nonfree-codec) を参照してください。 |

ベンダー SDK およびランタイムのライセンス条件については、[ライセンス](../../licenses.md#nonfree-sdk-and-codec-terms)を参照してください。
