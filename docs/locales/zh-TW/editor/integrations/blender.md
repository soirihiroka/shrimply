# Blender

在桌面版上，Shrimply 會使用本機安裝的 Blender 來讀取並算繪 `.blend` 檔案。在 macOS 上，預設的可執行檔路徑為 `/Applications/Blender.app/Contents/MacOS/Blender`。若要使用其他安裝位置，或在其他平台上設定 Blender，請開啟應用程式選單並選擇「設定 → 整合」。在 **Blender** 下方點擊 **選擇…**，然後選取 Blender 可執行檔。Shrimply 會檢查所選的可執行檔，並記住此設定供未來的專案使用。

Blender 會直接讀取檔案中繼資料，包含壓縮過的 `.blend` 檔案。設定的 Blender 安裝版本必須支援該檔案的版本。如果 Blender 無法開啟該檔案，匯入時會回報錯誤。

選取 Blender 後，請透過「新增 → 匯入媒體…」將 `.blend` 檔案匯入影片軌道，或直接將其拖曳至時間軸上。選取該項目即可在檢查器中選擇其場景、視圖層、攝影機與預覽設定。

Blender 來源在進行中繼資料檢查或算繪前需要經過核准。檔案與資料夾的信任設定請參閱[來源信任](../integrations.md#source-trust)。
