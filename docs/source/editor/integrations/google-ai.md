# Google AI

Connect a Google AI API key to run cloud Video Generation and Audio Generation
clips without hosting a local [Compute Server](../../servers/compute-server.md).
For self-hosted speech, segmentation, 3D camera tracking, OCR, and local
generation, see [Local AI](local-ai.md).

## Configure an API key

Open **Settings → Integrations → Google AI** and paste a Google AI API key, or
set the `GEMINI_API_KEY` environment variable before launching Shrimply. Once a
key is configured, Shrimply queries available Google AI video and audio
generation models automatically.

## Video and audio generation

On a video or audio track, choose **Add → Add clip… → Video Generation** or
**Audio Generation**. Pick a Google AI model in the Inspector's Effect tab,
enter your prompt and any reference media clips, and click **Generate**
(**Regenerate** replaces the generated clip).
