# Local AI

Shrimply runs locally without any AI services enabled. Optional speech,
generation, segmentation, camera tracking, and OCR tools run on a self-hosted
[Compute Server](../../servers/compute-server.md). For cloud video and audio
generation without hosting a GPU server, see [Google AI](google-ai.md).

## Connect an Inference Server

Run a [Compute Server](../../servers/compute-server.md) and add its URL (such as
`http://127.0.0.1:27487`) in **Settings → Servers → Inference Servers**, then
select the active device under **Compute**.

## Speech and voice

| Tool | How to use it | Backend |
| --- | --- | --- |
| Transcribe | Right-click an audio clip or audio track on the timeline and choose **Transcribe** to generate timed [captions](../media.md#captions). | Inference Server (CUDA or CPU) |
| Text to Speech | On an audio track, choose **Add → Add clip… → Text to Speech**, pick a model and optional reference clip in Effect, and click **Generate**. | Inference Server (CUDA or CPU) |
| Generate Speech | Select caption clips (or right-click a caption track) and choose **Generate Speech** to synthesize audio matching each caption's duration. | Inference Server (CUDA or CPU) |
| Voice Change | Add the Voice Change audio [modifier](../effects.md#modifier-catalog) to an audio clip and select a Pneuma voice model. | Inference Server (CUDA or CPU) |

## Video and audio generation

On a video or audio track, choose **Add → Add clip… → Video Generation** or
**Audio Generation**. Pick an Inference Server model (CUDA) in the Inspector's
Effect tab, enter your prompt and any reference media clips, and click
**Generate** (**Regenerate** replaces the generated clip).

## Segmentation, tracking, and OCR

| Tool | How to use it | Backend |
| --- | --- | --- |
| Segment Anything 2 | Add the Segment Anything 2 (or Transparent Fill) raster [modifier](../effects.md#three-ways-to-mask), place foreground/background points or a box on the preview canvas, and click **Analyze**. | Inference Server (CUDA or CPU) |
| 3D Camera Tracking | On a [3D Scene, `.obj`, or Gaussian Splatting clip](../media.md#3d-content), change **Camera source** from Custom to a visual track, choose COLMAP or VGGT-SLAM, and click **Analyze**. | Inference Server (COLMAP: CUDA/CPU; VGGT-SLAM: CUDA) |
| Preview Text Selection | Pause playback, click Text Selection on the [Preview left rail](../index.md#preview-tool-rail), and drag across text in the video frame to copy it (<kbd>Ctrl+C</kbd> / <kbd>⌘C</kbd>). | Inference Server (CUDA or CPU) |
