# Blender

在桌面版上，Shrimply 會使用本機安裝的 Blender，直接在時間軸上檢查並算繪 `.blend` 檔案。Blender 來源在檢查或算繪前需要經過核准；請參閱[來源信任](../integrations.md#source-trust)。

Blender 場景僅適用於本機桌面專案，不相容於共享的 [Project Server](../../servers/project-server.md) 專案或[網頁版編輯器](../web.md)。由於 Blender 在本機執行，且 `.blend` 檔案可能相依於專案伺服器之外的外部紋理、連結函式庫與其他檔案，請先將 Blender 場景算繪為媒體檔案，再加入共享專案。

## 設定

在 macOS 上，Shrimply 預設會檢查 `/Applications/Blender.app/Contents/MacOS/Blender`。若要選擇其他安裝位置（或在 Linux 與 Windows 上設定 Blender），請開啟 **設定 → 整合**，點擊 Blender 底下的 **選擇…**，然後選取 Blender 可執行檔。所選的 Blender 版本必須支援您的 `.blend` 檔案（包括壓縮過的 `.blend` 檔案）。

## 在時間軸上使用場景

將 `.blend` 檔案拖曳至影片軌道上，或選擇 **新增 → 匯入媒體…**。選取剪輯片段即可在檢查器中選擇其場景、視圖層、攝影機與預覽設定。
