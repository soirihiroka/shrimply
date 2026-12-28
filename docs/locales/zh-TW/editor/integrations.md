# 整合功能

在 **設定 → 整合** 下設定外部應用程式、AI 後端、攝影機 RAW 解碼器與程式碼自動完成（若要將 `shrimply` 與 `ebi` 安裝至您的 `PATH`，請參閱 [CLI](cli.md)）：

- [貼上媒體連結](media.md#pasting-media-links) 可讓您透過 yt-dlp 從 YouTube 與 X 匯入，或匯入直接的 Pixabay 檔案連結。
- [Blender](integrations/blender.md)：直接在視訊軌道上算繪 `.blend` 場景，並在屬性檢視器中選擇場景、檢視圖層與攝影機（僅限本機桌面專案；不相容於 [Project Server](../servers/project-server.md)）。
- [Manim](integrations/manim.md)：在時間軸上執行 ManimGL Python 場景，並將參數公開為屬性檢視器控制項（僅限本機桌面專案；不相容於 [Project Server](../servers/project-server.md)）。
- [非自由編解碼器](integrations/nonfree-codecs.md)：在桌面版上解碼 RED R3D（`.r3d`）與 Blackmagic RAW（`.braw`）片段。
- [本機 AI](integrations/local-ai.md)：透過自架的 [Inference Server](../servers/compute-server.md) 進行語音轉錄與合成、語音轉換、視訊與音訊生成、SAM 2 分割、3D 攝影機追蹤與預覽 OCR。
- [Google AI](integrations/google-ai.md)：使用 Google AI API 金鑰進行雲端視訊與音訊生成。
- [GitHub Copilot](integrations/copilot.md)：在原始碼編輯器中為[屬性運算式](../ebi/expressions.md)與 `.ebi` 檔案提供行內自動完成。

## 來源信任

Blender 與 Manim 檔案會以您的使用者帳戶執行程式碼，因此 Shrimply 在檢查或算繪不受信任的路徑前會請求核准：

- **信任 N 個檔案**會核准這些確切檔案路徑在後續編輯中的使用。
- **信任 N 個資料夾**會核准這些資料夾底下的所有內容，包含新建立的檔案。

核准紀錄儲存在 **設定 → 信任**（受信任的來源），而非 `.shrimplydb` 專案檔案內；將檔案移出受信任的路徑時會再次提示。信任範圍適用於該檔案匯入或執行的任何內容。這並非沙盒環境，因此請僅核准由您控管或信任的檔案。

[Ebi](../ebi/quickstart.md)（`.ebi`）場景是在 Ebi 的受限直譯器內執行，不會執行外部程式。
