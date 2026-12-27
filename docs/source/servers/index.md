# Servers

Shrimply edits and exports locally without a server. Two optional self-hosted
servers, both configured in **Settings → Servers**, add shared editing and
remote GPU inference.

| Server | Settings section | Purpose | Default port | Sign-in |
| --- | --- | --- | --- | --- |
| [Project Server](project-server.md) | Project Servers | Shared projects, revision history, synced media, and live capture relay | `27486` | Username and password |
| [Compute Server](compute-server.md) | Inference Servers | Speech-to-text, text-to-speech, voice conversion, preview OCR, SAM 2 segmentation, 3D camera tracking, and video generation | `27487` | None (trusted network or proxy) |

## Which server to run

- Solo local editing does not need either server.
- Run a [Project Server](project-server.md) to collaborate on shared timelines,
  sync media across machines, or manage project revisions from the [CLI](../editor/cli.md).
- Run a [Compute Server](compute-server.md) on an x86-64 Linux machine (with an
  NVIDIA GPU for CUDA models, or CPU-only for supported models) and add it under
  **Settings → Servers → Inference Servers**. For cloud video and audio
  generation without hosting a server, use a [Google AI API key](../editor/integrations/google-ai.md).

To build or run either server from source, see [Server Development](development.md).
