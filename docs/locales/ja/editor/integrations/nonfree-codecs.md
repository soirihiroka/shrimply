# 非フリーコーデック

Linux、macOS、Windows ビルドでは、分離されたコーデックワーカープロセスと対応するベンダーアダプターを介して、ローカルの RED R3D（`.r3d`）および Blackmagic RAW（`.braw`）クリップを開くことができます。エディターは標準の FFmpeg パスを維持し、ベンダー SDK なしでビルドされます。

## RED R3D および Blackmagic RAW

| 形式 | 対応環境 | セットアップ |
| --- | --- | --- |
| RED R3D (`.r3d`) | Linux x86-64 Flatpak、Apple Silicon macOS アプリ、Windows x86-64 ZIP | ワーカーバイナリが同梱されています。**設定 → 連携 → 非フリーコーデック** を開いてエンドユーザー使用許諾契約を確認し、アダプターとランタイムライブラリをダウンロードしたうえで、新しいクリップに対するデコードのオン・オフを切り替えてください。 |
| Blackmagic RAW (`.braw`) およびカスタムビルド | ソースビルド | ベンダー SDK を使用してワーカーおよびベンダーアダプターをビルドし、`SHRIMPLY_BRAW_WORKER` または `SHRIMPLY_RED_WORKER` にワーカー実行ファイルのパスを指定してください。ビルドフラグ、SDK バージョン、パッケージングの詳細については、[vendor/nonfree-codec/README.md](https://github.com/soirihiroka/shrimply/tree/main/vendor/nonfree-codec) を参照してください。 |

## フレーム転送

開かれた各 RAW クリップは専用のワーカープロセスで実行されます。デコードされた RGB48 CPU フレームは、借用された iceoryx2 サンプルを使用して共有メモリ経由で余分なコピーなしに転送されます。オプションの CUDA アダプターと互換性のある NVIDIA レンダラーを備えた Linux 環境では、RED クリップを CUDA IPC 経由で GPU 上で直接展開・デモザイク処理し、Vulkan に転送できます。

ベンダー SDK およびランタイムのライセンス条件については、[ライセンス](../../licenses.md#nonfree-sdk-and-codec-terms)を参照してください。
