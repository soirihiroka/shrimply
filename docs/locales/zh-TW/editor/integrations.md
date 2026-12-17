# 整合功能

在 **設定 → 整合功能** 中設定外部應用程式、AI 後端、攝影機 RAW 解碼器與程式碼自動補全（若要將 `shrimply` 與 `ebi` 安裝至 `PATH`，請參閱 [CLI](cli.md)）：

- [Blender](integrations/blender.md)：直接在影片軌道上算繪 `.blend` 場景，並在檢查器中選擇場景、視圖層與攝影機。
- [Manim](integrations/manim.md)：在時間軸上執行 ManimGL Python 場景，並將參數公開為檢查器控制項。
- [非自由編解碼器](integrations/nonfree-codecs.md)：在桌面版解碼 RED R3D（`.r3d`）與 Blackmagic RAW（`.braw`）片段。
- [本機 AI](integrations/local-ai.md)：透過自架[推論伺服器](../servers/compute-server.md)提供語音轉文字與語音合成、聲音轉換、影片與音訊生成、SAM 2 分割、3D 相機追蹤與預覽 OCR。
- [Google AI](integrations/google-ai.md)：使用 Google AI API 金鑰進行雲端影片與音訊生成。
- [GitHub Copilot](integrations/copilot.md)：在原始碼編輯器中為[屬性運算式](../ebi/expressions.md)與 `.ebi` 檔案提供行內補全。

## 來源信任

Blender 與 Manim 檔案會以您的使用者帳戶執行程式碼，因此 Shrimply 在檢查或算繪不受信任的路徑前會請求核准：

- **信任 N 個檔案**會核准這些確切檔案路徑在後續編輯中的使用。
- **信任 N 個資料夾**會核准這些資料夾底下的所有內容，包含新建立的檔案。

核准紀錄儲存在 **設定 → 信任**（受信任的來源），而非 `.shrimp` 專案檔案內；將檔案移出受信任的路徑時會再次提示。信任範圍適用於該檔案匯入或執行的任何內容。這並非沙盒環境，因此請僅核准由您控管或信任的檔案。

[Ebi](../ebi/quickstart.md)（`.ebi`）場景是在 Ebi 的受限直譯器內執行，不會執行外部程式。
