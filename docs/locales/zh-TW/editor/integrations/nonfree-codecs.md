# 非自由編解碼器

Linux、macOS 與 Windows 建置版本可透過隔離的編解碼器背景工作程序與對應的廠商轉接器，開啟本機的 RED R3D（`.r3d`）與 Blackmagic RAW（`.braw`）剪輯片段。編輯器仍保有標準 FFmpeg 路徑，且建置時不包含廠商 SDK。

## RED R3D 與 Blackmagic RAW

| 格式 | 可用性 | 設定方式 |
| --- | --- | --- |
| RED R3D（`.r3d`） | Linux x86-64 Flatpak、Apple Silicon macOS 應用程式、Windows x86-64 ZIP | 隨附背景工作程序二進位檔。開啟 **設定 → 整合 → 非自由編解碼器** 以檢閱使用者授權合約並下載轉接器與執行時期函式庫，接著切換是否對新剪輯片段啟用解碼。 |
| Blackmagic RAW（`.braw`）與自訂建置 | 原始碼建置 | 使用廠商 SDK 建置背景工作程序與廠商轉接器，然後將 `SHRIMPLY_BRAW_WORKER` 或 `SHRIMPLY_RED_WORKER` 指向該背景工作程序可執行檔。建置旗標、SDK 版本與封裝細節請參閱 [vendor/nonfree-codec/README.md](https://github.com/soirihiroka/shrimply/tree/main/vendor/nonfree-codec)。 |

## 影格傳輸

每個開啟的 RAW 剪輯片段都會在獨立的背景工作程序中執行。解碼後的 RGB48 CPU 影格會透過借用的 iceoryx2 樣本經由共享記憶體傳輸，不需額外複製。在配備選用 CUDA 轉接器與相容 NVIDIA 算繪器的 Linux 上，RED 剪輯片段可透過 CUDA IPC 直接在 GPU 上進行解壓縮與去馬賽克（debayer），並傳輸至 Vulkan。

廠商 SDK 與執行時期的授權條款請參閱[授權條款](../../licenses.md#nonfree-sdk-and-codec-terms)。
