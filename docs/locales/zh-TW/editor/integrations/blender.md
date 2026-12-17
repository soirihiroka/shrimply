# Blender

在桌面版上，Shrimply 會使用本機安裝的 Blender，直接在時間軸上檢查並算繪 `.blend` 檔案。Blender 來源在檢查或算繪前需要經過核准；請參閱[來源信任](../integrations.md#source-trust)。

## 設定

在 macOS 上，Shrimply 預設會檢查 `/Applications/Blender.app/Contents/MacOS/Blender`。若要選擇其他安裝位置（或在 Linux 與 Windows 上設定 Blender），請開啟 **設定 → 整合功能**，點擊 Blender 底下的 **選擇…**，然後選取 Blender 可執行檔。所選的 Blender 版本必須支援您的 `.blend` 檔案（包括壓縮過的 `.blend` 檔案）。

## 在時間軸上使用場景

將 `.blend` 檔案拖曳至影片軌道上，或選擇 **新增 → 匯入媒體…**。選取剪輯片段即可在檢查器中選擇其場景、視圖層、攝影機與預覽設定。
