# 整合功能

Shrimply 可與設定於**設定 → 整合功能**底下的外部應用程式、編解碼器及開發者工具整合：

- **[Blender](integrations/blender.md)** — 直接在時間軸上算圖 `.blend` 場景。
- **[Manim](integrations/manim.md)** — 執行 ManimGL Python 場景，並在檢查器中公開參數。
- **[非自由編解碼器](integrations/nonfree-codecs.md)** — 解碼 Blackmagic RAW（`.braw`）與 RED（`.r3d`）片段。
- **[GitHub Copilot](integrations/copilot.md)** — 在「程式碼」分頁中為屬性運算式與獨立的 Ebi 檔案提供行內建議。
- **[CLI](cli.md)** — 將 `shrimply` 與 `ebi` 指令安裝至您的 `PATH`。

## 來源信任

Blender 與 Manim 檔案可能會以您的使用者帳戶權限執行任意程式碼。在檢視或算圖尚未核准的檔案之前，Shrimply 會先跳出提示。選項包括**取消**、**信任 N 個檔案**與**信任 N 個資料夾**。

- **信任 N 個檔案**涵蓋這些確切路徑後續的編輯內容。
- **信任 N 個資料夾**涵蓋這些資料夾下的所有內容，包括新增的檔案。

核准紀錄會儲存在**設定 → 受信任的來源**，而非專案檔案中。若將檔案移出受信任的路徑，系統會再次觸發提示。

信任範圍會延伸至該檔案所匯入或執行的任何內容——這並非沙盒環境。請僅核准由您控管或您信任其作者的檔案。

[Ebi](../ebi/quickstart.md)（`.ebi`）場景是在 Ebi 的受限編譯器內執行，不會執行任意外部程式。
