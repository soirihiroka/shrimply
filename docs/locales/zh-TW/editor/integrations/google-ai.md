# Google AI

連接 Google AI API 金鑰，即可在不架設本機[運算伺服器](../../servers/compute-server.md)的情況下執行雲端影片生成與音訊生成片段。若要使用自架的語音、分割、3D 相機追蹤、OCR 與本機生成，請參閱[本機 AI](local-ai.md)。

## 設定 API 金鑰

開啟 **設定 → 整合功能 → Google AI** 並貼上 Google AI API 金鑰，或在啟動 Shrimply 前設定 `GEMINI_API_KEY` 環境變數。金鑰設定完成後，Shrimply 會自動查詢可用的 Google AI 影片與音訊生成模型。

## 影片與音訊生成

在影片或音訊軌道上，選擇 **新增 → 新增片段… → 影片生成** 或 **音訊生成**。於檢查器的「效果」分頁中挑選 Google AI 模型，輸入提示詞與任意參考媒體片段，然後點擊 **生成**（**重新生成**會取代已生成的片段）。
