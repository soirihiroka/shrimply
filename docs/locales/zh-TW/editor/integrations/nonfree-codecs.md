# 非自由編解碼器

Linux、macOS 與 Windows 桌面建置版本可透過隔離的背景工作程序解碼本機 RED R3D（`.r3d`）與 Blackmagic RAW（`.braw`）素材，無需將專有廠商 SDK 封裝進主編輯器二進位檔中。

## 依格式設定

| 格式 | 可用性 | 設定方式 |
| --- | --- | --- |
| RED R3D（`.r3d`） | Linux x86-64 Flatpak、Apple Silicon macOS 應用程式、Windows x86-64 建置版本 | 開啟 **設定 → 整合功能 → 非自由編解碼器**，檢閱廠商授權合約，下載轉接器與執行時期函式庫，然後針對新剪輯片段開啟解碼。 |
| Blackmagic RAW（`.braw`）與自訂建置 | 原始碼建置 | 使用廠商 SDK 建置背景工作程序與廠商轉接器，然後將 `SHRIMPLY_BRAW_WORKER` 或 `SHRIMPLY_RED_WORKER` 指向該背景工作程序可執行檔。SDK 版本與建置旗標請參閱 [vendor/nonfree-codec/README.md](https://github.com/soirihiroka/shrimply/tree/main/vendor/nonfree-codec)。 |

廠商 SDK 與執行時期的授權條款請參閱[授權條款](../../licenses.md#nonfree-sdk-and-codec-terms)。
